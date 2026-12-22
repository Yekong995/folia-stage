use std::error::Error;

use crate::error::error::LRCLib;
use crate::lrclib::lrclib_structs::{LyricDetails, TrackDetails};
use crate::model::e5_base::E5BaseInt8;
use crate::structs::stage_structs::StageNeteaseLyricSource;
use crate::{cosine_similarity, is_same_version, strip_significant_version};

use reqwest::Client;
use saphyr::{LoadableYamlNode, Yaml};
use tracing::info;
use zhconv::{Variant, zhconv};

static URL: &str = "https://lrclib.net";

/// LRCLib 搜素歌词
async fn search(
    client: &Client,
    keyword: &str,
    duration: u128,
    artist: &str,
    album: &str,
    model: &E5BaseInt8,
) -> Result<(u64, f32), Box<dyn Error + Send + Sync>> {
    let keyword = strip_significant_version(keyword); // 尽可能移除可能导致搜索命中率降低的单词
    let search_url = format!("{}{}{}", URL, "/api/v2/search?q=", keyword);
    let response = client.get(search_url).send().await?;
    info!("LRCLib 搜索中...");

    if response.status() != 200 {
        Err(LRCLib::CodeError(response.status().into()))?
    }

    let mut arr: Vec<TrackDetails> = response.json().await?;
    if arr.is_empty() {
        Err(LRCLib::MatchFailed)?
    }

    let len = arr.len().min(10);
    let arr = &mut arr[..len]; // To avoid arr size smaller than expected

    let mut texts = Vec::with_capacity(3 + arr.len() * 3);
    texts.push(format!("query: {}", keyword));
    texts.push(format!("query: {}", artist));
    texts.push(format!("query: {}", album));

    let mut valid_indices = Vec::new();
    for (idx, track) in arr.iter().enumerate() {
        if track.duration.is_some() {
            texts.push(format!("query: {}", track.track_name));
            texts.push(format!("query: {}", track.artist_name));
            texts.push(format!("query: {}", track.album_name));
            valid_indices.push(idx);
        }
    }

    info!("LRCLib 开始计算相似度");
    let vectors = model.embed_async(texts).await?;

    let target_kw_vec = &vectors[0];
    let target_artist_vec = &vectors[1];
    let target_album_vec = &vectors[2];

    // 计算每条 track 的总分，找出最高分
    let mut best_points = 0.0f32;
    let mut best_idx = None;

    for (i, &track_idx) in valid_indices.iter().enumerate() {
        let track = &arr[track_idx];
        let track_dur = track.duration.unwrap();
        let mut points = 0.0f32;

        // 基础规则分
        let diff_dur = track_dur.abs_diff(duration);
        if diff_dur <= 5000 {
            points -= (diff_dur / 10000) as f32; // 时间越接近扣越少
        }
        if track.has_word_sync {
            points += 0.5;
        }
        if is_same_version(&keyword, &track.track_name) {
            points += 1.0;
        } else {
            points -= 1.5;
        }

        // 取出该 track 对应的 3 个向量
        let base = 3 + i * 3;
        let kw_sim = cosine_similarity(target_kw_vec, &vectors[base]);
        let artist_sim = cosine_similarity(target_artist_vec, &vectors[base + 1]);
        let album_sim = cosine_similarity(target_album_vec, &vectors[base + 2]);

        // 语义分：可以按权重累加（歌名权重最高，歌手次之，专辑作为加分项）
        // 或者直接用加权连续分替代阈值：
        points += kw_sim * 3.0 + artist_sim * 2.0 + album_sim * 1.0;

        if points > best_points {
            best_points = points;
            best_idx = Some(track_idx);
        }
    }

    Ok((arr.get(best_idx.unwrap()).unwrap().id.clone(), best_points))
}

/// LRCLib 获得歌词，统一格式为 Netease Lyrics
pub async fn fetch_lyric(
    client: &Client,
    keyword: &str,
    duration: u128,
    artist: &str,
    album: &str,
    model: &E5BaseInt8,
) -> Result<(StageNeteaseLyricSource, f32), Box<dyn Error + Send + Sync>> {
    let (id, points) = match search(&client, keyword, duration, artist, album, &model).await {
        Ok((id, points)) => (id, points),
        Err(e) => return Err(e),
    };

    let url = format!("{}/api/get/{}", URL, id);
    let response = client.get(&url).send().await?;
    if response.status() != 200 {
        Err(LRCLib::CodeError(response.status().into()))?
    }
    let lyrics: LyricDetails = response.json().await?;

    if lyrics.instrumental {
        Err(LRCLib::LyricsMissing(lyrics.name))?
    }

    // LRCLib 现在几乎每份歌词都包含 lyricsfile 因此不对其他变量进行解析
    if let Some(lyricsfile) = lyrics.lyricsfile {
        let lyric = match parse_yaml(lyricsfile) {
            Ok(lyric) => lyric,
            Err(e) => return Err(e),
        };
        let netease_lyric = StageNeteaseLyricSource::from_yrc(lyric);
        info!("LRCLib 成功获取歌词");
        return Ok((netease_lyric, points));
    }

    Err(LRCLib::WordsnLineMissing)?
}

/// 传入 YAML 进行解析并转换格式成网易格式歌词
fn parse_yaml(data: String) -> Result<String, Box<dyn Error + Send + Sync>> {
    let lyrics = Yaml::load_from_str(&data)?;
    let lyric = &lyrics[0];

    let lines = lyric["lines"].as_vec().unwrap();
    if lines.is_empty() {
        Err(LRCLib::WordsnLineMissing)?
    }

    let mut structured_lrc: Vec<String> = Vec::new();
    let mut last_end_ms: Option<i64> = None;
    for line in lines {
        let Some(start_ms) = line
            .as_mapping_get("start_ms")
            .and_then(|ms| ms.as_integer())
        else {
            continue;
        };

        // 有些句子不携带结束时间，比如最后一句
        let end_ms = line.as_mapping_get("end_ms").and_then(|ms| ms.as_integer());
        // 统一用 as_mapping_get 获取，并过滤掉空数组情况
        let words = line
            .as_mapping_get("words")
            .and_then(|w| w.as_sequence())
            .filter(|ws| !ws.is_empty());

        if let Some(prev_end) = last_end_ms {
            let gap = start_ms - prev_end;
            if gap >= 1000 {
                structured_lrc.push(format!("[{},{}]", prev_end, gap));
            }
        }

        let line_end = end_ms.unwrap_or_else(|| {
            words
                .and_then(|ws| ws.last())
                .and_then(|w| w.as_mapping_get("start_ms"))
                .and_then(|ms| ms.as_integer())
                .map(|s| s + 500)
                .unwrap_or(start_ms)
        });

        let line_dur = (line_end - start_ms).max(0);
        let mut yrc_line = format!("[{},{}]", start_ms, line_dur);

        if let Some(words) = words {
            for (i, w) in words.iter().enumerate() {
                let w_text = w
                    .as_mapping_get("text")
                    .and_then(|t| t.as_str())
                    .unwrap_or("");
                let w_start = w
                    .as_mapping_get("start_ms")
                    .and_then(|ms| ms.as_integer())
                    .unwrap_or(start_ms);
                // 下一个字的 start_ms，最后一个字用当前行的 line_end 兜底
                let w_end = words
                    .get(i + 1)
                    .and_then(|next| next.as_mapping_get("start_ms"))
                    .and_then(|ms| ms.as_integer())
                    .unwrap_or(line_end);

                let w_dur = (w_end - w_start).max(0);
                yrc_line.push_str(&format!("({},{},0){}", w_start, w_dur, w_text));
            }
        } else {
            let text = line
                .as_mapping_get("text")
                .and_then(|t| t.as_str())
                .unwrap_or("");
            // 补回缺失的 `,0`，与上面的 YRC 词元格式保持一致
            yrc_line.push_str(&format!("({},{},0){}", start_ms, line_dur, text));
        }

        last_end_ms = Some(line_end);
        structured_lrc.push(yrc_line);
    }

    Ok(zhconv(&structured_lrc.join("\n"), Variant::ZhHans))
}

#[cfg(test)]
mod tests {

    use reqwest::header::HeaderMap;

    use crate::{
        lrclib::lrclib_service::{fetch_lyric, parse_yaml, search},
        model::e5_base::E5BaseInt8,
    };

    #[tokio::test]
    async fn lrclib_search_test() {
        let ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36";
        let mut header = HeaderMap::new();
        header.insert("User-Agent", ua.parse().unwrap());
        let client = reqwest::Client::builder()
            .default_headers(header)
            .build()
            .unwrap();
        let model = E5BaseInt8::new().unwrap();
        let keyword = "Where Did U Go (G.E.M. 重生版)"
            .replace(" ", "+")
            .to_string();
        let duration = 4 * 60 + 42;
        let result = search(
            &client,
            &keyword,
            duration,
            "G.E.M.".into(),
            "I AM GLORIA".into(),
            &model,
        )
        .await;

        println!("{:#?}", result);
    }

    #[tokio::test]
    async fn lrclib_fetch_test() {
        let ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36";
        let mut header = HeaderMap::new();
        header.insert("User-Agent", ua.parse().unwrap());
        let client = reqwest::Client::builder()
            .default_headers(header)
            .build()
            .unwrap();
        let model = E5BaseInt8::new().unwrap();
        let keyword = "原来你什么都不要".to_string();
        let duration = 3 * 60 + 43;
        let result = fetch_lyric(
            &client,
            &keyword,
            duration,
            "Stefanie Sun".into(),
            "自选集".into(),
            &model,
        )
        .await;

        println!("{:#?}", result);
    }

    #[test]
    fn parse_yaml_test() {
        let _data = "version: '1.0'\nmetadata:\n  title: 唯一 - Only One\n  artist: G.E.M.\n  album: G.E.M.\n  duration_ms: 254000\n  instrumental: false\n  language: z1\nlines:\n- text: 你真的懂唯一的定義\n  start_ms: 15086\n  end_ms: 22424\n  words:\n  - text: 你真的懂唯一的定義\n    start_ms: 15086\n- text: 並不簡單如呼吸\n  start_ms: 24419\n  end_ms: 27000\n  words:\n  - text: 並不簡單如呼吸\n    start_ms: 24419\n- text: 你真的希望你能釐清\n  start_ms: 28888\n  end_ms: 33000\n  words:\n  - text: 你真的希望你能釐清\n    start_ms: 28888\n- text: 若沒交心 怎麼說明？\n  start_ms: 34645\n  end_ms: 39000\n  words:\n  - text: '若沒交心 '\n    start_ms: 34645\n  - text: 怎麼說明？\n    start_ms: 35462\n- text: 我真的愛你\n  start_ms: 40664\n  end_ms: 44037\n  words:\n  - text: 我真的愛你\n    start_ms: 40664\n- text: 句句不輕易\n  start_ms: 47028\n  end_ms: 50000\n  words:\n  - text: 句句不輕易\n    start_ms: 47028\n- text: 眼神中飄移\n  start_ms: 53643\n  end_ms: 57039\n  words:\n  - text: 眼神中飄移\n    start_ms: 53643\n- text: 總是在關鍵時刻清楚洞悉\n  start_ms: 59851\n  end_ms: 66000\n  words:\n  - text: 總是在關鍵時刻清楚洞悉\n    start_ms: 59851\n- text: 你的不堅定\n  start_ms: 67456\n  end_ms: 70000\n  words:\n  - text: 你的不堅定\n    start_ms: 67456\n- text: 配合我顛沛流離\n  start_ms: 72919\n  end_ms: 77000\n  words:\n  - text: 配合我顛沛流離\n    start_ms: 72919\n- text: 死去中清醒\n  start_ms: 80278\n  end_ms: 83292\n  words:\n  - text: 死去中清醒\n    start_ms: 80278\n- text: 明白你背著我聰明\n  start_ms: 86020\n  end_ms: 91000\n  words:\n  - text: 明白你背著我聰明\n    start_ms: 86020\n- text: 那些我想說的 沒說的話 (沒說的話)\n  start_ms: 107659\n  end_ms: 112000\n  words:\n  - text: '那些我想說的 '\n    start_ms: 107659\n  - text: '沒說的話 '\n    start_ms: 109081\n  - text: (沒說的話)\n    start_ms: 111383\n- text: 有時我懷疑呢 只是我傻瓜 (傻瓜)\n  start_ms: 114746\n  end_ms: 118206\n  words:\n  - text: '有時我懷疑呢 '\n    start_ms: 114746\n  - text: '只是我傻瓜 '\n    start_ms: 116937\n  - text: (傻瓜)\n    start_ms: 118074\n- text: 但如果真的愛不會算計\n  start_ms: 121152\n  end_ms: 124281\n  words:\n  - text: 但如果真的愛不會算計\n    start_ms: 121152\n- text: 愛是不嫉妒 不張狂 不求自己\n  start_ms: 125410\n  end_ms: 127365\n  words:\n  - text: '愛是不嫉妒 '\n    start_ms: 125410\n  - text: '不張狂 '\n    start_ms: 125868\n  - text: 不求自己\n    start_ms: 127091\n- text: 無關你的回應 永不止息\n  start_ms: 128618\n  end_ms: 130742\n  words:\n  - text: '無關你的回應 '\n    start_ms: 128618\n  - text: 永不止息\n    start_ms: 130247\n- text: 你知道 我真的愛你\n  start_ms: 132689\n  end_ms: 134148\n  words:\n  - text: '你知道 '\n    start_ms: 132689\n  - text: 我真的愛你\n    start_ms: 133225\n- text: 沒人能比擬\n  start_ms: 140243\n  end_ms: 142011\n  words:\n  - text: 沒人能比擬\n    start_ms: 140243\n- text: 眼神沒肯定\n  start_ms: 146906\n  end_ms: 150000\n  words:\n  - text: 眼神沒肯定\n    start_ms: 146906\n- text: 總是在關鍵時刻清楚洞悉\n  start_ms: 153342\n  end_ms: 158000\n  words:\n  - text: 總是在關鍵時刻清楚洞悉\n    start_ms: 153342\n- text: 你的不堅定\n  start_ms: 160511\n  end_ms: 161466\n  words:\n  - text: 你的不堅定\n    start_ms: 160511\n- text: 配合我顛沛流離\n  start_ms: 165853\n  end_ms: 167000\n  words:\n  - text: 配合我顛沛流離\n    start_ms: 165853\n- text: 死去中清醒\n  start_ms: 172932\n  end_ms: 177383\n  words:\n  - text: 死去中清醒\n    start_ms: 172932\n- text: 明白你背著我聰明\n  start_ms: 179579\n  end_ms: 183343\n  words:\n  - text: 明白你背著我聰明\n    start_ms: 179579\n- text: 我知道 愛本質無異\n  start_ms: 186156\n  end_ms: 190000\n  words:\n  - text: '我知道 '\n    start_ms: 186156\n  - text: 愛本質無異\n    start_ms: 187639\n- text: 是因為人多得擁擠\n  start_ms: 192978\n  end_ms: 196000\n  words:\n  - text: 是因為人多得擁擠\n    start_ms: 192978\n- text: 你不想證明\n  start_ms: 200393\n  end_ms: 203110\n  words:\n  - text: 你不想證明\n    start_ms: 200393\n- text: 證明我是你唯一\n  start_ms: 205939\n  end_ms: 210000\n  words:\n  - text: 證明我是你唯一\n    start_ms: 205939\n- text: 證明我是你唯一\n  start_ms: 213146\n  end_ms: 217000\n  words:\n  - text: 證明我是你唯一\n    start_ms: 213146\nplain: |-\n  你真的懂唯⼀的定義\n  並不簡單如呼吸\n  你真的希望你能厘清\n  若沒交心 怎麽說明？\n\n  我真的愛你\n  句句不輕易\n  眼神中飄移\n  總是在關鍵時刻清楚洞悉\n\n  你的不堅定\n  配合我顛沛流離\n  死去中清醒\n  明白你背著我聰明\n\n  那些我想說的 沒說的話 (沒說的話)\n  有時我懷疑呢 只是我傻瓜 (傻瓜)\n  但如果真的愛不會算計\n  愛是不嫉妒 不張狂 不求自己\n  無關你的回應 永不止息\n\n  你知道 我真的愛你\n  沒人能比擬\n  眼神沒肯定\n  總是在關鍵時刻清楚洞悉\n\n  你的不堅定\n  配合我顛沛流離\n  死去中清醒\n  明白你背著我聰明\n\n  我知道 愛本質無異\n  是因為人多得擁擠\n  你不想證明\n  證明我是你唯⼀\n\n  證明我是你唯一\n";

        let data2 = "version: '1.0'\nmetadata:\n  title: 如果雨之后\n  artist: Eric Chou\n  album: 如果雨之后\n  duration_ms: 282478\n  instrumental: false\nlines:\n- text: 如果雨之後 淚還不停流\n  start_ms: 20700\n  end_ms: 28660\n- text: ''\n  start_ms: 28660\n  end_ms: 40420\n- text: 如果悲傷後 眼神更執著\n  start_ms: 40420\n  end_ms: 46740\n- text: 那一雙不能牽的手\n  start_ms: 46740\n  end_ms: 50010\n- text: 那疼愛已無人簽收\n  start_ms: 50010\n  end_ms: 53450\n- text: 像片雲 奔走在天空沒盡頭\n  start_ms: 53450\n  end_ms: 59730\n- text: 如果雨之後 心還是嫉妒\n  start_ms: 59730\n  end_ms: 67970\n- text: 如果悲傷後 我少了溫度\n  start_ms: 67970\n  end_ms: 73910\n- text: 不想要誰將你呵護\n  start_ms: 73910\n  end_ms: 77140\n- text: 可什麼我都留不住\n  start_ms: 77140\n  end_ms: 80630\n- text: 我們還沒結束 我好不服輸\n  start_ms: 80630\n  end_ms: 87140\n- text: 我只想說 我認真地愛過\n  start_ms: 87140\n  end_ms: 93210\n- text: 兩個相愛的人究竟犯什麼錯\n  start_ms: 93210\n  end_ms: 98340\n- text: 需要愛得如此折磨\n  start_ms: 98340\n  end_ms: 101880\n- text: 我 是深深地愛過\n  start_ms: 101880\n  end_ms: 106700\n- text: 你在我的心中 從沒有離開過\n  start_ms: 106700\n  end_ms: 111980\n- text: 如果你要走也帶我走\n  start_ms: 111980\n  end_ms: 118100\n- text: ''\n  start_ms: 118100\n  end_ms: 136980\n- text: 如果雨之後 心還是痛苦\n  start_ms: 136980\n  end_ms: 144310\n- text: ''\n  start_ms: 144310\n  end_ms: 147160\n- text: 如果悲傷後 我少了溫度\n  start_ms: 147160\n  end_ms: 152650\n- text: 我懷念我們的相處\n  start_ms: 152650\n  end_ms: 155990\n- text: 還沒把裂縫都彌補\n  start_ms: 155990\n  end_ms: 159450\n- text: 還沒給你幸福 我怎能服輸\n  start_ms: 159450\n  end_ms: 165720\n- text: 我只想說 我認真地愛過\n  start_ms: 165720\n  end_ms: 172200\n- text: 兩個相愛的人究竟犯什麼錯\n  start_ms: 172200\n  end_ms: 176660\n- text: 需要愛得如此折磨\n  start_ms: 176660\n  end_ms: 180620\n- text: 我 是深深地愛過\n  start_ms: 180620\n  end_ms: 185420\n- text: 你在我的心中 從沒有離開過\n  start_ms: 185420\n  end_ms: 190340\n- text: 如果你要走也帶我走\n  start_ms: 190340\n  end_ms: 195890\n- text: 沒保護好你的我\n  start_ms: 195890\n  end_ms: 198740\n- text: 有什麼資格奢求\n  start_ms: 198740\n  end_ms: 202280\n- text: 再聽一次你愛我\n  start_ms: 202280\n  end_ms: 205240\n- text: 你有沒有聽說？\n  start_ms: 205240\n  end_ms: 208740\n- text: 我已經面帶笑容\n  start_ms: 208740\n  end_ms: 212390\n- text: 成為約定好的我\n  start_ms: 212390\n  end_ms: 215690\n- text: 等著你重頭再來過\n  start_ms: 215690\n  end_ms: 222960\n- text: 誰都沒錯 都認真地愛過\n  start_ms: 222960\n  end_ms: 229950\n- text: 在命運面前才懂人有多脆弱\n  start_ms: 229950\n  end_ms: 235110\n- text: 阻止不了誰離開我\n  start_ms: 235110\n  end_ms: 239430\n- text: 我 是深深地愛過\n  start_ms: 239430\n  end_ms: 243760\n- text: 沒有人能取代 你在我的心中\n  start_ms: 243760\n  end_ms: 248250\n- text: 你從來沒有離開過 如果你要走也帶我走\n  start_ms: 248250\n  end_ms: 259070\n- text: ''\n  start_ms: 259070\nplain: |-\n  如果雨之後 淚還不停流\n  如果悲傷後 眼神更執著\n  那一雙不能牽的手\n  那疼愛已無人簽收\n  像片雲 奔走在天空沒盡頭\n\n  如果雨之後 心還是嫉妒\n  如果悲傷後 我少了溫度\n  不想要誰將你呵護\n  可什麼我都留不住\n  我們還沒結束 我好不服輸\n\n  我只想說 我認真地愛過\n  兩個相愛的人究竟犯什麼錯\n  需要愛得如此折磨\n\n  我 是深深地愛過\n  你在我的心中 從沒有離開過\n  如果你要走也帶我走\n\n  如果雨之後 心還是痛苦\n  如果悲傷後 我少了溫度\n  我懷念我們的相處\n  還沒把裂縫都彌補\n  還沒給你幸福 我怎能服輸\n\n  我只想說 我認真地愛過\n  兩個相愛的人究竟犯什麼錯\n  需要愛得如此折磨\n\n  我 是深深地愛過\n  你在我的心中 從沒有離開過\n  如果你要走也帶我走\n\n  沒保護好你的我\n  有什麼資格奢求\n  再聽一次你愛我\n  你有沒有聽說？\n  我已經面帶笑容\n  成為約定好的我\n  等著你重頭再來過\n\n  誰都沒錯 都認真地愛過\n  在命運面前才懂人有多脆弱\n  阻止不了誰離開我\n\n  我 是深深地愛過\n  沒有人能取代 你在我的心中\n  你從來沒有離開過 如果你要走也帶我走\n";

        let _ = parse_yaml(data2.to_string());
    }
}
