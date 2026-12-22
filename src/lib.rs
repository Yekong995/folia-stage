pub mod error;
pub mod global;
pub mod lrclib;
pub mod model;
pub mod netease;
pub mod structs;

use std::error::Error;
use std::fs::File;
use std::io::BufReader;
use std::sync::{Arc, LazyLock};

use crate::error::error::*;
use crate::global::global::{HARMLESS_AC, SIGNIFICANT_REGEX};
use crate::lrclib::lrclib_service;
use crate::model::e5_base::E5BaseInt8;
use crate::netease::netease_service;
use crate::structs::stage_structs::{
    StageApi, StageLyricsClockRequest, StageLyricsRequest, StageNeteaseLyricSource,
};

use arc_swap::ArcSwap;
use dirs;
use tracing::{error, info};
use zhconv::{Variant, zhconv};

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
pub fn get_stage_api() -> Result<(String, String), Box<dyn Error>> {
    let data_dir = dirs::data_dir().ok_or(UtilError::DirError)?;

    let folia_connection_data = data_dir.join("folia").join("stage").join("connection.json");
    if !folia_connection_data.exists() {
        Err(UtilError::FileMissing)?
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
    keyword: &str,
    duration: u128,
    artist: &str,
    album: &str,
    model: &E5BaseInt8,
) -> Result<StageNeteaseLyricSource, Box<dyn Error + Send + Sync>> {
    let keyword = &zhconv(keyword, Variant::ZhHans);
    let (lrclib_res, netease_res) = tokio::join!(
        lrclib_service::fetch_lyric(client, keyword, duration, artist, album, model,),
        netease_service::fetch_lyric(client, keyword, duration, artist, album, model)
    );

    let mut errors = Vec::new();

    let best_lyric = [("netease", netease_res), ("lrclib", lrclib_res)]
        .into_iter()
        .filter_map(|(source, res)| match res {
            Ok((lyric, points)) => {
                info!("{source} 命中，points: {points:.2}"); // 可选：打印所有成功源的分数方便对比
                Some((source, lyric, points))
            }
            Err(e) => {
                error!("{source} failed: {e}");
                errors.push((source, e));
                None
            }
        })
        // max_by 遇到相等时会选后者；这里用 reverse 语义，或直接在数组里先放 netease 再放 lrclib，
        // 这样分数相同时就能保留靠后的 lrclib
        .max_by(|(_, _, p1), (_, _, p2)| p1.total_cmp(p2));

    if let Some((source, lyric, points)) = best_lyric {
        info!("最终选择来源: {source}, points: {points:.2}");
        Ok(lyric)
    } else {
        let details = errors
            .into_iter()
            .map(|(s, e)| format!("{s}: {e}"))
            .collect::<Vec<_>>()
            .join("; ");
        Err(LyricError::AllSourcesFailed(details).into())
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

/// 从标题中剔除无害词
fn strip_harmless(title: &str) -> String {
    let mut result = String::with_capacity(title.len());
    HARMLESS_AC.replace_all_with(title, &mut result, |_mat, _matched_text, _dst| true);
    result
}

/// 轻量归一化：全角括号/点转半角
fn normalize_title(title: &str) -> String {
    title
        .chars()
        .map(|c| match c {
            '（' => '(',
            '）' => ')',
            '【' => '[',
            '】' => ']',
            '．' => '.',
            _ => c,
        })
        .collect()
}

/// 移除歌曲标题中包含特殊版本标记
pub fn strip_significant_version(title: &str) -> String {
    let normalized = normalize_title(title);
    let cleaned = strip_harmless(&normalized);
    cleaned
}

/// 提取匹配到的所有版本关键词（用于严格对比两首歌的版本标记是否一致）
fn extract_version_tags(title: &str) -> Vec<String> {
    let normalized = normalize_title(title);
    let cleaned = strip_harmless(&normalized);
    let mut tags: Vec<String> = SIGNIFICANT_REGEX
        .find_iter(&cleaned)
        .map(|m| m.as_str().to_lowercase().replace(' ', ""))
        .collect();
    tags.sort();
    tags.dedup();
    tags
}

/// 判断两首歌是否为严格意义上的同一版本
pub fn is_same_version(title_a: &str, title_b: &str) -> bool {
    extract_version_tags(title_a) == extract_version_tags(title_b)
}

#[cfg(test)]
mod test {
    use crate::strip_significant_version;

    #[test]
    fn extract_version_tag() {
        let a = strip_significant_version("好不容易（《华灯初上》 片尾曲）");
        println!("{:?}", a);
    }
}
