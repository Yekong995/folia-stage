use std::collections::HashMap;
use std::error::Error;

use reqwest::Client;
use serde_json::Value;
use tracing::info;

use crate::error::error::Netease::{self, EapiRequestFailed};
use crate::model::e5_base::E5BaseInt8;
use crate::netease::eapi::*;
use crate::netease::netease_structs::NeteaseTrackDetails;
use crate::structs::stage_structs::StageNeteaseLyricSource;
use crate::{cosine_similarity, is_same_version, strip_significant_version};

/// Netease 搜索歌词
async fn search(
    client: &Client,
    keyword: &str,
    duration: u128,
    artist: &str,
    album: &str,
    model: &E5BaseInt8,
) -> Result<(u64, f32), Box<dyn Error + Send + Sync>> {
    if artist.contains("周杰伦") || artist.contains("Jay Chou") || artist.contains("周杰倫") {
        Err(Netease::NeteaseArtistError)?
    }
    info!("Netease 搜索中...");
    let keyword = strip_significant_version(&keyword); // 尽可能移除可能导致搜索命中率降低的单词

    let mut data = HashMap::new();
    data.insert("s".into(), keyword.clone());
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
    if json_data.get("code").and_then(Value::as_i64) != Some(200) {
        Err(Netease::NeteaseSearchFailed(response))?
    }

    let mut track_details: Vec<NeteaseTrackDetails> = Vec::new();
    let Some(song_lists) = json_data
        .get("result")
        .and_then(|v| v.get("songs"))
        .and_then(Value::as_array)
    else {
        Err(Netease::NeteaseMatchFailed)?
    };

    for song in song_lists.iter().take(10) {
        let title = song
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("未知歌曲");
        let nartist = song
            .get("artists")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| a.get("name").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "未知艺术家".to_string());
        let nalbum = song
            .get("album")
            .and_then(|k| k.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("未知专辑");
        let nduration = song.get("duration").and_then(Value::as_u64);
        let id = song.get("id").and_then(Value::as_u64);

        track_details.push(NeteaseTrackDetails {
            id: id.unwrap_or_default(),
            title: title.to_string(),
            artist: nartist,
            album: nalbum.to_string(),
            duration_ms: nduration.unwrap_or_default() as u128,
        });
    }

    let mut texts = Vec::with_capacity(3 + track_details.len() * 3);
    texts.push(format!("query: {}", keyword));
    texts.push(format!("query: {}", artist));
    texts.push(format!("query: {}", album));

    let mut valid_indices = Vec::new();
    for (idx, track) in track_details.iter().enumerate() {
        // 只有时长大于 0 才视为有效数据（等价于原来的 track.duration.is_some()）
        if track.duration_ms > 0 {
            texts.push(format!("query: {}", track.title));
            texts.push(format!("query: {}", track.artist));
            texts.push(format!("query: {}", track.album));
            valid_indices.push(idx);
        }
    }

    if valid_indices.is_empty() {
        Err(Netease::IndicesEmpty)?
    }

    info!("Netease 开始计算相似度");
    let vectors = model.embed_async(texts).await?;

    let target_kw_vec = &vectors[0];
    let target_artist_vec = &vectors[1];
    let target_album_vec = &vectors[2];

    // 计算每条 track 的总分，找出最高分
    let mut best_points = 0.0f32;
    let mut best_idx = None;

    for (i, &track_idx) in valid_indices.iter().enumerate() {
        let track = &track_details[track_idx];
        let mut points = 0.0f32;

        // 基础规则分：注意网易云是毫秒，这里除以 1000 转为秒再与目标 duration 比较
        // （如果你传入的 duration 也是毫秒，请改成 track.duration_ms.abs_diff(duration) <= 5000）
        let diff_dur = track.duration_ms.abs_diff(duration);
        if diff_dur <= 5000 {
            points -= (diff_dur / 10000) as f32; // 时间越接近扣越少
        }
        if is_same_version(&keyword, &track.title) {
            points += 1.0;
        } else {
            points -= 1.5;
        }

        // 取出该 track 对应的 3 个向量
        let base = 3 + i * 3;
        let kw_sim = cosine_similarity(target_kw_vec, &vectors[base]);
        let artist_sim = cosine_similarity(target_artist_vec, &vectors[base + 1]);
        let album_sim = cosine_similarity(target_album_vec, &vectors[base + 2]);

        // 语义分：按权重累加（歌名权重最高，歌手次之，专辑作为加分项）
        points += kw_sim * 3.0 + artist_sim * 2.0 + album_sim * 1.0;

        if points > best_points {
            best_points = points;
            best_idx = Some(track_idx);
        }
    }

    // 取出得分最高的歌曲
    if let Some(idx) = best_idx {
        let best_track = &track_details[idx];
        return Ok((best_track.id, best_points));
    }

    Err(Netease::NeteaseMatchFailed)?
}

/// Netease 抓取歌词
pub async fn fetch_lyric(
    client: &Client,
    keyword: &str,
    duration: u128,
    artist: &str,
    album: &str,
    model: &E5BaseInt8,
) -> Result<(StageNeteaseLyricSource, f32), Box<dyn Error + Send + Sync>> {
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
        .map_err(|e| EapiRequestFailed(e.to_string()))?;

    let json_data: Value = serde_json::from_str(&response)?;
    if json_data.get("code").and_then(Value::as_i64) != Some(200) {
        Err(Netease::NeteaseFetchFailed(id, response))?
    }

    // 优先提取 yrc 逐字歌词，无则回退到 lrc 普通歌词（忽略 tlyric / ytlrc 翻译）
    if let Some(yrc) = extract_valid_lyric(&json_data, "yrc") {
        info!("Netease 成功获取歌词");
        return Ok((StageNeteaseLyricSource::from_yrc(yrc), points + 0.5)); // 网易的 YRC 本身是逐字歌词，这里做逐字歌词分数补偿
    }

    if let Some(lrc) = extract_valid_lyric(&json_data, "lrc") {
        info!("Netease 成功获取歌词");
        return Ok((StageNeteaseLyricSource::from_lrc(lrc), points));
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

#[cfg(test)]
mod tests {

    use std::error::Error;

    use crate::{
        model::e5_base::E5BaseInt8, netease::netease_service::fetch_lyric,
        netease::netease_service::search,
    };

    #[tokio::test]
    async fn netease_search_test() -> Result<(), Box<dyn Error + Send + Sync>> {
        let client = reqwest::Client::new();
        let model = E5BaseInt8::new().unwrap();
        let keyword = "Where Did U Go (G.E.M. 重生版)"
            .replace(" ", "+")
            .to_string();
        let duration = 4 * 60 + 42;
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
        let keyword = "Love Story".into();
        let duration = 0;
        let _result = fetch_lyric(
            &client,
            keyword,
            duration,
            "Taylor Swift".into(),
            "".into(),
            &model,
        )
        .await;

        Ok(())
    }
}
