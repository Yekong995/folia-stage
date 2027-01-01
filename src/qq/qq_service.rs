use std::collections::HashMap;
use std::error::Error;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::error::QQ;
use crate::global::global::{ALBUM_WEIGHT, ARTIST_WEIGHT, DURATION_SCALE, TITLE_WEIGHT};
use crate::global::scoring::{version_score, version_tags};
use crate::model::e5_base::E5BaseInt8;
use crate::qq::decrypter::{
    create_xml_document, decrypt_lyrics, get_node_attribute, recursion_find_element,
};
use crate::qq::qq_structs::*;
use crate::structs::lrc_format::{UnifiedLines, UnifiedWords};
use crate::{cosine_similarity, parse_lrc, strip_significant_version};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use regex::Regex;
use reqwest::Client;
use serde_json::Value;
use tracing::info;

static MILLIS_PER_DAY: u128 = 24 * 60 * 60 * 1000;
static SEARCH_ID_RANGE: u128 = 100000000000000;
static COMM: MobileComm = MobileComm {
    ct: 11,
    cv: "1003006",
    v: "1003006",
    os_ver: "15",
    phone_type: "24122RKC7C",
    rom: "Redmi/miro/miro:15/AE3A.240806.005/OS2.0.102.0.VOMCNXM:user/release-keys",
    tme_app_id: "qqmusiclight",
    net_type: "NETWORK_WIFI",
    udid: "0",
    uid: "0",
};

static QRC_LINE_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([0-9]+),([0-9]+)\]").unwrap());

static QRC_WORD_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([^\r\n]*?)\(([0-9]+),([0-9]+)\)").unwrap());

static LRC_LINE_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[[0-9]+:[0-9]{2}(?:[.:][0-9]+)?\]").unwrap());

/// QQ 搜索歌曲元数据
async fn search(
    client: &Client,
    keyword: &str,
    duration: u128,
    artist: &str,
    album: &str,
    model: &E5BaseInt8,
) -> Result<(QQTrackDetails, f32), Box<dyn Error + Send + Sync>> {
    info!("QQ 搜索中...");
    let search_keyword = &strip_significant_version(&keyword);
    let safe_keyword: String = search_keyword.chars().take(60).collect();
    let search_id = rand::random_range(0..SEARCH_ID_RANGE)
        + SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() % MILLIS_PER_DAY;

    let param = MobileSearchParam {
        search_id: search_id.to_string(),
        remoteplace: "search.android.keyboard",
        query: safe_keyword,
        search_type: 7,
        num_per_page: 10,
        page_num: 1,
        highlight: 0,
        nqc_flag: 0,
        page_id: 1,
        grp: 1,
    };

    let body = MobileBody {
        comm: COMM,
        requests: MobileRequest {
            module: "music.search.SearchCgiService",
            method: "DoSearchForQQMusicLite",
            param,
        },
    };

    let resp = client
        .post("https://u.y.qq.com/cgi-bin/musicu.fcg")
        .json(&body)
        .send()
        .await?;
    if !resp.status().is_success() {
        Err(QQ::SearchFailed)?
    }
    let data = resp.json::<Value>().await?;

    if data["code"] != 0 || data["requests"]["code"] != 0 {
        Err(QQ::SearchFailed)?
    }

    let data_arr = data["requests"]["data"]["body"]["item_song"]
        .as_array()
        .ok_or(QQ::TrackMissing)?;
    if data_arr.is_empty() {
        Err(QQ::TrackMissing)?
    }

    let tracks: Vec<QQTrackDetails> = data_arr
        .iter()
        .filter_map(|song| {
            let id = song["id"].as_u64()?;
            let title = song["title"].as_str()?.to_owned();

            let artist = song["singer"]
                .as_array()?
                .iter()
                .filter_map(|s| s["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ");

            let album = song["album"]["name"].as_str().unwrap_or("").to_owned();

            let duration_ms = song["interval"].as_u64().unwrap_or_default() as u128 * 1000;

            if duration_ms > 0 {
                Some(QQTrackDetails {
                    id,
                    title,
                    artist,
                    album,
                    duration_ms,
                })
            } else {
                None
            }
        })
        .collect();

    if tracks.is_empty() {
        Err(QQ::TrackMissing)?
    }

    info!("QQ 开始计算相似度");
    let mut texts = Vec::with_capacity(3 + data_arr.len() * 3);
    texts.push(format!("query: {}", keyword));
    texts.push(format!("query: {}", artist));
    texts.push(format!("query: {}", album));

    for track in &tracks {
        texts.push(format!("query: {}", track.title));
        texts.push(format!("query: {}", track.artist));
        texts.push(format!("query: {}", track.album));
    }

    let vectors = model.embed_async(texts).await?;

    if vectors.len() != (tracks.len() + 1) * 3 {
        Err(QQ::MatchedFailed)?
    }

    let (target, candidates) = vectors.split_at(3);

    let mut best_points = 0.0f32;
    let mut best_tracks = None;

    let has_artist = !artist.trim().is_empty();
    let has_album = !album.trim().is_empty();

    let target_tags = version_tags(keyword);

    for (track, vecs) in tracks.iter().zip(candidates.chunks_exact(3)) {
        let candidate_tags = version_tags(&track.title);

        let version_points = version_score(&target_tags, &candidate_tags);

        let duration_penalty = if duration > 0 {
            track.duration_ms.abs_diff(duration) as f32 / DURATION_SCALE
        } else {
            0.0
        };

        let kw_sim = cosine_similarity(&target[0], &vecs[0]);

        let artist_sim = if has_artist && !track.artist.trim().is_empty() {
            cosine_similarity(&target[1], &vecs[1])
        } else {
            0.0
        };

        let album_sim = if has_album && !track.album.trim().is_empty() {
            cosine_similarity(&target[2], &vecs[2])
        } else {
            0.0
        };

        let semantic_points =
            kw_sim * TITLE_WEIGHT + artist_sim * ARTIST_WEIGHT + album_sim * ALBUM_WEIGHT;

        let points = semantic_points + version_points - duration_penalty;

        if points > best_points {
            best_points = points;
            best_tracks = Some(track);
        }
    }

    let best_track = best_tracks.ok_or(QQ::MatchedFailed)?;

    info!("QQ 歌词搜索完成");

    Ok((best_track.to_owned(), best_points))
}

/// QQ 抓取歌词
pub async fn fetch_lyric(
    client: &Client,
    keyword: &str,
    duration: u128,
    artist: &str,
    album: &str,
    model: &E5BaseInt8,
) -> Result<(Vec<UnifiedLines>, f32), Box<dyn Error + Send + Sync>> {
    let (qtrack, point) = search(client, keyword, duration, artist, album, model).await?;

    let album_name = STANDARD.encode(qtrack.album);
    let singer_name = STANDARD.encode(qtrack.artist);
    let song_name = STANDARD.encode(qtrack.title);

    let param = MobileFetchParam {
        album_name: album_name,
        crypt: 1,
        ct: 19,
        cv: 2111,
        interval: (qtrack.duration_ms / 1000) as u64,
        lrc_t: 0,
        qrc: 1,
        qrc_t: 0,
        roma: 0,
        roma_t: 0,
        singer_name: singer_name,
        song_id: qtrack.id,
        song_name: song_name,
        trans: 0,
        trans_t: 0,
        qq_param_type: 0,
    };

    let body = MobileBody {
        comm: COMM,
        requests: MobileRequest {
            module: "music.musichallSong.PlayLyricInfo",
            method: "GetPlayLyricInfo",
            param: param,
        },
    };

    let resp = client
        .post("https://u.y.qq.com/cgi-bin/musicu.fcg")
        .json(&body)
        .send()
        .await?;
    if !resp.status().is_success() {
        Err(QQ::FetchFailed)?
    }
    let data: Value = resp.json().await?;

    if data["code"] != 0 || data["requests"]["code"] != 0 {
        Err(QQ::FetchFailed)?
    }

    let encrypted_lyric = data["requests"]["data"]["lyric"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(QQ::FetchFailed)?;

    let decrypted = decrypt_lyrics(encrypted_lyric).ok_or(QQ::DecryptFailed)?;
    if decrypted.is_empty() {
        Err(QQ::LyricMissing)?
    }
    let doc = create_xml_document(&decrypted)?;

    let mut data: HashMap<String, String> = HashMap::new();
    data.insert("Lyric_1".into(), "lyric".into());

    let mut lyrics = HashMap::new();
    recursion_find_element(&doc, &data, &mut lyrics);
    let dom = lyrics.get("lyric").copied();

    let lyric = get_node_attribute(dom, "LyricContent")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or(QQ::LyricMissing)?;

    if QRC_LINE_REGEX.is_match(lyric) {
        let yrc = parse_qrc(lyric)?;

        info!("QQ 成功获取逐字歌词");

        return Ok((yrc, point + 0.5));
    }

    if LRC_LINE_REGEX.is_match(lyric) {
        info!("QQ 成功获取逐行歌词");
        let lrc = parse_lrc(lyric, duration);
        return Ok((lrc, point));
    }

    Err(QQ::LyricMissing)?
}

/// 将 QQ QRC 逐字歌词转换为网易云 YRC 格式
/// 解析 QRC 格式并转换成项目统一格式
fn parse_qrc(lyric: &str) -> Result<Vec<UnifiedLines>, QQ> {
    let mut structured_lyric = Vec::new();
    let mut lines = QRC_LINE_REGEX.captures_iter(lyric).peekable();

    let parse_ms = |s: &str| s.parse::<u128>().map_err(|_| QQ::LyricMissing);

    while let Some(line) = lines.next() {
        let header = line.get(0).unwrap();
        let start = header.end();

        let end = lines
            .peek()
            .and_then(|next| next.get(0))
            .map(|m| m.start())
            .unwrap_or(lyric.len());

        let content = lyric[start..end].trim_end();

        if content.is_empty() {
            continue;
        }

        let mut qrc_line = UnifiedLines {
            start_ms: parse_ms(&line[1])?,
            line_duration: parse_ms(&line[2])?,
            words_by_words: Vec::new(),
        };

        let mut last_end = 0;

        for word in QRC_WORD_REGEX.captures_iter(content) {
            let text = &word[1];

            last_end = word.get(0).unwrap().end();

            if text.is_empty() {
                continue;
            }

            qrc_line.words_by_words.push(UnifiedWords {
                words: text.to_string(),
                start_ms: parse_ms(&word[2])?,
                words_duration: parse_ms(&word[3])?,
            });
        }

        if last_end == 0 {
            // 存在行时间轴但没有逐字时间轴时，整行作为一个词
            qrc_line.words_by_words.push(UnifiedWords {
                words: content.to_string(),
                start_ms: qrc_line.start_ms,
                words_duration: qrc_line.line_duration,
            });
        } else if last_end < content.len() {
            // 将末尾没有时间标签的标点等文本追加到最后一个词
            if let Some(last_word) = qrc_line.words_by_words.last_mut() {
                last_word.words.push_str(&content[last_end..]);
            }
        }

        if !qrc_line.words_by_words.is_empty() {
            structured_lyric.push(qrc_line);
        }
    }

    if structured_lyric.is_empty() {
        Err(QQ::LyricMissing)?
    }

    Ok(structured_lyric)
}

#[cfg(test)]
mod test {
    use std::error::Error;

    use crate::model::e5_base::E5BaseInt8;
    use crate::qq::qq_service::{fetch_lyric, search};

    use reqwest::Client;
    use reqwest::header::{self, HeaderMap};
    use tracing::Level;

    #[tokio::test]
    async fn qq_search_test() -> Result<(), Box<dyn Error + Send + Sync>> {
        tracing_subscriber::fmt::init();
        let ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36";
        let mut header = HeaderMap::new();
        header.insert(header::USER_AGENT, ua.parse().unwrap());
        let client = Client::builder().default_headers(header).build()?;

        let model = E5BaseInt8::new().unwrap();
        let keyword = "烟花易冷".to_string();
        let duration = (4 * 60 + 19) * 1000;
        let _result = search(
            &client,
            &keyword,
            duration,
            "周杰伦".into(),
            "".into(),
            &model,
        )
        .await?;

        Ok(())
    }

    #[tokio::test]
    async fn qq_fetch_test() -> Result<(), Box<dyn Error + Send + Sync>> {
        tracing_subscriber::fmt().with_max_level(Level::INFO).init();
        let ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36";
        let mut header = HeaderMap::new();
        header.insert(header::USER_AGENT, ua.parse().unwrap());
        let client = Client::builder().default_headers(header).build()?;

        let model = E5BaseInt8::new().unwrap();
        let keyword = "烟花易冷".to_string();
        let duration = (4 * 60 + 19) * 1000;
        let _result = fetch_lyric(
            &client,
            &keyword,
            duration,
            "周杰伦".into(),
            "".into(),
            &model,
        )
        .await?;

        Ok(())
    }
}
