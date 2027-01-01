use std::collections::HashMap;
use std::error::Error;
use std::sync::LazyLock;

use regex::Regex;
use reqwest::Client;
use serde_json::Value;
use tracing::info;

use crate::error::error::Netease;
use crate::global::global::{
    ALBUM_WEIGHT, ARTIST_WEIGHT, DURATION_SCALE, MAX_DURATION_PENALTY, TITLE_WEIGHT,
};
use crate::global::scoring::{version_score, version_tags};
use crate::model::e5_base::E5BaseInt8;
use crate::netease::eapi::*;
use crate::netease::netease_structs::NeteaseTrackDetails;
use crate::structs::lrc_format::{UnifiedLines, UnifiedWords};
use crate::{cosine_similarity, parse_lrc, strip_significant_version};

static WORD_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\(([0-9]+),([0-9]+),[0-9]+\)").unwrap());

/// Netease 搜索歌曲元数据
async fn search(
    client: &Client,
    keyword: &str,
    duration: u128,
    artist: &str,
    album: &str,
    model: &E5BaseInt8,
) -> Result<(u64, f32), Box<dyn Error + Send + Sync>> {
    if artist.contains("周杰伦") || artist.contains("Jay Chou") || artist.contains("周杰倫") {
        return Err(Netease::NeteaseArtistError.into());
    }

    info!("Netease 搜索中...");

    // 搜索使用清洗后的关键词，匹配时保留原始标题中的版本信息
    let search_keyword = strip_significant_version(keyword);

    let mut data = HashMap::new();
    data.insert("s".into(), search_keyword);
    data.insert("limit".into(), "10".into());
    data.insert("offset".into(), "0".into());
    data.insert("type".into(), "1".into());
    data.insert("csrf_token".into(), "".into());

    let eapi_client = EapiHelper::with_client(client.clone());
    let response = eapi_client
        .post("https://interface3.music.163.com/eapi/search/get", data)
        .await
        .map_err(|e| Netease::EapiRequestFailed(e.to_string()))?;

    let json_data: Value = serde_json::from_str(&response)?;

    if json_data["code"] != 200 {
        return Err(Netease::NeteaseSearchFailed(response).into());
    }

    let song_lists = json_data["result"]["songs"]
        .as_array()
        .ok_or(Netease::NeteaseMatchFailed)?;

    let tracks: Vec<NeteaseTrackDetails> = song_lists
        .iter()
        .take(10)
        .filter_map(|song| {
            let id = song["id"].as_u64()?;
            let duration_ms = song["duration"].as_u64()? as u128;
            let title = song["name"].as_str()?.trim();

            if id == 0 || duration_ms == 0 || title.is_empty() {
                return None;
            }

            let artist = song["artists"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|a| a["name"].as_str())
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();

            let album = song["album"]["name"]
                .as_str()
                .unwrap_or_default()
                .to_owned();

            Some(NeteaseTrackDetails {
                id,
                title: title.to_owned(),
                artist,
                album,
                duration_ms,
            })
        })
        .collect();

    if tracks.is_empty() {
        return Err(Netease::IndicesEmpty.into());
    }

    info!("Netease 开始计算相似度");

    let mut texts = Vec::with_capacity((tracks.len() + 1) * 3);

    texts.push(format!("query: {keyword}"));
    texts.push(format!("query: {artist}"));
    texts.push(format!("query: {album}"));

    for track in &tracks {
        texts.push(format!("query: {}", track.title));
        texts.push(format!("query: {}", track.artist));
        texts.push(format!("query: {}", track.album));
    }

    let vectors = model.embed_async(texts).await?;

    if vectors.len() != (tracks.len() + 1) * 3 {
        return Err(Netease::NeteaseMatchFailed.into());
    }

    let (target, candidates) = vectors.split_at(3);

    let mut best_points = 0.0f32;
    let mut best_id = None;

    let has_artist = !artist.trim().is_empty();
    let has_album = !album.trim().is_empty();

    let target_tags = version_tags(keyword);

    for (track, vecs) in tracks.iter().zip(candidates.chunks_exact(3)) {
        let candidate_tags = version_tags(&track.title);

        let version_points = version_score(&target_tags, &candidate_tags);

        let duration_penalty = if duration > 0 {
            (track.duration_ms.abs_diff(duration) as f32 / DURATION_SCALE).min(MAX_DURATION_PENALTY)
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
            best_id = Some(track.id);
        }
    }

    let best_id = best_id.ok_or(Netease::NeteaseMatchFailed)?;

    info!("Netease 歌曲搜索完成");

    Ok((best_id, best_points))
}

/// Netease 抓取歌词
pub async fn fetch_lyric(
    client: &Client,
    keyword: &str,
    duration: u128,
    artist: &str,
    album: &str,
    model: &E5BaseInt8,
) -> Result<(Vec<UnifiedLines>, f32), Box<dyn Error + Send + Sync>> {
    let (id, points) = match search(client, keyword, duration, artist, album, model).await {
        Ok((id, points)) => (id, points),
        Err(e) => return Err(e),
    };

    let mut data = HashMap::new();
    data.insert("id".into(), id.to_string());
    data.insert("cp".into(), "false".into());
    data.insert("lv".into(), "0".into());
    data.insert("kv".into(), "0".into());
    data.insert("tv".into(), "0".into());
    data.insert("rv".into(), "0".into());
    data.insert("yv".into(), "0".into());
    data.insert("ytv".into(), "0".into());
    data.insert("yrv".into(), "0".into());
    data.insert("csrf_token".into(), "".into());

    let eapi_client = EapiHelper::with_client(client.clone());
    let response = eapi_client
        .post("https://interface3.music.163.com/eapi/song/lyric/v1", data)
        .await
        .map_err(|e| Netease::EapiRequestFailed(e.to_string()))?;

    let json_data: Value = serde_json::from_str(&response)?;
    if json_data.get("code").and_then(Value::as_i64) != Some(200) {
        Err(Netease::NeteaseFetchFailed(id, response))?
    }

    // 优先提取 yrc 逐字歌词，无则回退到 lrc 普通歌词（忽略 tlyric / ytlrc 翻译）
    if let Some(yrc) = extract_valid_lyric(&json_data, "yrc") {
        info!("Netease 成功获取歌词");
        let unified_lyric = parse_yrc(&yrc);
        return Ok((unified_lyric, points + 0.5)); // 网易的 YRC 本身是逐字歌词，这里做逐字歌词分数补偿
    }

    if let Some(lrc) = extract_valid_lyric(&json_data, "lrc") {
        info!("Netease 成功获取歌词");
        let unified_lyric = parse_lrc(&lrc, duration);
        return Ok((unified_lyric, points));
    }

    Err(Netease::LyricsMissing(id))?
}

/// 从指定字段（"yrc" 或 "lrc"）提取有效歌词，过滤空歌词、纯音乐和无时间轴内容
fn extract_valid_lyric(json_data: &Value, key: &str) -> Option<String> {
    let lyric = json_data
        .get(key)
        .and_then(|v| v.get("lyric"))
        .and_then(Value::as_str)?
        .trim();

    if lyric.is_empty() || lyric.contains("纯音乐，请欣赏") {
        return None;
    }

    // 确保至少包含一行时间戳歌词（跳过开头的 {"t":0,"c":[...]} 制作人信息行）
    let has_timestamp_line = lyric.lines().any(|line| line.trim_start().starts_with('['));

    if !has_timestamp_line {
        return None;
    }

    Some(lyric.to_string())
}

/// 解析 YRC 格式并转换成项目统一格式
fn parse_yrc(lyric: &str) -> Vec<UnifiedLines> {
    lyric
        .lines()
        .filter_map(|line| {
            let line = line.trim_start().strip_prefix('[')?;
            let (time_data, line_data) = line.split_once(']')?;
            let (start_ms, line_dur) = time_data.split_once(',')?;

            let mut yrc_line = UnifiedLines {
                start_ms: start_ms.parse().ok()?,
                line_duration: line_dur.parse().ok()?,
                words_by_words: Vec::new(),
            };

            let mut tags = WORD_TAG.captures_iter(line_data).peekable();

            while let Some(tag) = tags.next() {
                let w_start = tag[1].parse::<u128>().ok()?;
                let w_dur = tag[2].parse::<u128>().ok()?;

                let text_start = tag.get(0)?.end();
                let text_end = match tags.peek() {
                    Some(next) => next.get(0)?.start(),
                    None => line_data.len(),
                };

                let text = &line_data[text_start..text_end];

                if text.is_empty() {
                    continue;
                }

                yrc_line.words_by_words.push(UnifiedWords {
                    words: text.to_string(),
                    start_ms: w_start,
                    words_duration: w_dur,
                });
            }

            (!yrc_line.words_by_words.is_empty()).then_some(yrc_line)
        })
        .collect()
}

#[cfg(test)]
mod tests {

    use std::error::Error;

    use tracing::Level;

    use crate::{
        model::e5_base::E5BaseInt8, netease::netease_service::fetch_lyric,
        netease::netease_service::search,
    };

    #[tokio::test]
    async fn netease_search_test() -> Result<(), Box<dyn Error + Send + Sync>> {
        tracing_subscriber::fmt()
            .with_max_level(Level::DEBUG)
            .init();
        let client = reqwest::Client::new();
        let model = E5BaseInt8::new().unwrap();
        let keyword = "Where Did U Go (G.E.M. 重生版)".to_string();
        let duration = (4 * 60 + 42) * 1000;
        let _result = search(
            &client,
            &keyword,
            duration,
            "G.E.M.".into(),
            "I AM GLORIA".into(),
            &model,
        )
        .await?;

        Ok(())
    }

    #[tokio::test]
    async fn netease_fetch_test() -> Result<(), Box<dyn Error + Send + Sync>> {
        let client = reqwest::Client::new();
        let model = E5BaseInt8::new()?;
        let keyword = "至少还有你".to_string();
        let duration = (4 * 60 + 34) * 1000;
        let _result =
            fetch_lyric(&client, &keyword, duration, "".into(), "".into(), &model).await?;

        Ok(())
    }
}
