pub mod lrclib;
pub mod model;
pub mod netease;
pub mod structs;

use std::error::Error;
use std::fs::File;
use std::io::BufReader;
use std::sync::{Arc, LazyLock};

use crate::lrclib::lrclib_service;
use crate::model::e5_base::Embedder;
use crate::netease::netease_service;
use crate::structs::stage_structs::{
    StageLyricsClockRequest, StageLyricsRequest, StageNeteaseLyricSource,
};

use arc_swap::ArcSwap;
use dirs;
use serde::Deserialize;
use tracing::info;

/// connection.json 内固定变量
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StageApi {
    base_url: String,
    token: String,
}

/// StageLyricsClockRequest 全局变量锁
pub static STAGE_LYRICS_CLOCK: LazyLock<ArcSwap<StageLyricsClockRequest>> =
    LazyLock::new(|| ArcSwap::from_pointee(StageLyricsClockRequest::default()));

/// 更新播放器状态和当前的时间校准 Folia 的内部时钟
pub fn update_position(position_ms: u128, paused: bool) {
    STAGE_LYRICS_CLOCK.rcu(|current| {
        let mut next = (**current).clone();
        next.position_ms = position_ms;
        next.paused = Some(paused);
        next
    });
}

/// 更新播放器的状态
pub fn update_status(paused: bool) {
    STAGE_LYRICS_CLOCK.rcu(|current| {
        let mut next = (**current).clone();
        next.paused = Some(paused);
        next
    });
}

/// 返回 StageLyricsClockRequest
pub fn get_stage_lyrics_clock() -> Arc<StageLyricsClockRequest> {
    STAGE_LYRICS_CLOCK.load_full()
}

/// StageLyricsSession 全局变量锁
pub static STAGE_LYRICS_SESSION: LazyLock<ArcSwap<StageLyricsRequest>> =
    LazyLock::new(|| ArcSwap::from_pointee(StageLyricsRequest::default()));

/// 查询 Folia 生成的 connection.json 并自动返回接口信息
///
/// # Return
///
/// baseUrl: String
///
/// token: String
pub fn get_stage_api() -> Result<(String, String), Box<dyn Error>> {
    let data_dir = dirs::data_dir().ok_or("无法获取系统数据目录")?;

    let folia_connection_data = data_dir.join("folia").join("stage").join("connection.json");
    if !folia_connection_data.exists() {
        return Err("文件不存在，请开启 Folia 切换至 Stage API 后重试".into());
    }

    let file = File::open(folia_connection_data)?;
    let reader = BufReader::new(file);
    let stage_api: StageApi = serde_json::from_reader(reader)?;

    Ok((stage_api.base_url, stage_api.token))
}

/// 自动选择分数最高的歌词返回
/// 相同则先选择 LRCLib
pub async fn auto_select_lyric(
    client: &reqwest::Client,
    keyword: String,
    duration: u64,
    artist: String,
    album: String,
    model: &Embedder,
) -> Result<StageNeteaseLyricSource, Box<dyn Error>> {
    let (lrclib_res, netease_res) = tokio::join!(
        lrclib_service::fetch_lyric(
            client,
            keyword.clone(),
            duration,
            artist.clone(),
            album.clone(),
            model,
        ),
        netease_service::fetch_lyric(client, keyword, duration, artist, album, model)
    );

    let (lrclib_lyric, lrclib_points) = match lrclib_res {
        Ok((lyric, points)) => (lyric, points),
        Err(e) => return Err(e),
    };

    let (netease_lyric, netease_points) = match netease_res {
        Ok((lyric, points)) => (lyric, points),
        Err(e) => return Err(e),
    };

    if lrclib_points >= netease_points {
        info!(
            "采用 LRCLib | LRCLib -> {:.3} Netease -> {:.3}",
            lrclib_points, netease_points
        );
        return Ok(lrclib_lyric);
    } else {
        info!(
            "采用 Netease | LRCLib -> {:.3} Netease -> {:.3}",
            lrclib_points, netease_points
        );
        return Ok(netease_lyric);
    }
}

/// 计算余弦相似度
///
/// # Output
///
/// f32
fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}
