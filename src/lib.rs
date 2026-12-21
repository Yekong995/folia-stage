use std::error::Error;
use std::fs::File;
use std::io::BufReader;
use std::sync::{Arc, LazyLock};

use arc_swap::ArcSwap;
use dirs;
use serde::Deserialize;

mod structs;
use structs::stage_structs::StageLyricsClockRequest;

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
