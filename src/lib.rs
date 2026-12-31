pub mod error;
pub mod global;
pub mod lrclib;
pub mod model;
pub mod netease;
pub mod qq;
pub mod structs;

use std::error::Error;
use std::fs::File;
use std::io::BufReader;
use std::sync::Arc;

use crate::error::error::*;
use crate::global::global::{HARMLESS_AC, SIGNIFICANT_REGEX, STAGE_LYRICS_CLOCK};
use crate::lrclib::lrclib_service;
use crate::model::e5_base::E5BaseInt8;
use crate::netease::netease_service;
use crate::qq::qq_service;
use crate::structs::stage_structs::{StageApi, StageLyricsClockRequest, StageNeteaseLyricSource};

use dirs;
use tracing::{error, info};
use zhconv::{Variant, zhconv};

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
pub fn get_stage_api() -> Result<(String, String), Box<dyn Error + Send + Sync>> {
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

/// 计算余弦相似度
///
/// # Output
///
/// f32
fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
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
    let (lrclib_res, netease_res, qq_res) = tokio::join!(
        lrclib_service::fetch_lyric(client, keyword, duration, artist, album, model),
        netease_service::fetch_lyric(client, keyword, duration, artist, album, model),
        qq_service::fetch_lyric(client, keyword, duration, artist, album, model)
    );

    let mut errors = Vec::new();

    let best_lyric = [
        ("netease", netease_res),
        ("lrclib", lrclib_res),
        ("qq", qq_res),
    ]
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
    .filter(|(_, _, points)| points.is_finite() && *points > 0.0)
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
mod version_score_tests {
    use super::global::scoring::{version_score, version_tags};

    fn score(target: &str, candidate: &str) -> f32 {
        version_score(&version_tags(target), &version_tags(candidate))
    }

    fn assert_score(target: &str, candidate: &str, expected: f32) {
        let actual = score(target, candidate);

        assert!(
            (actual - expected).abs() < 0.0001,
            "target={target}, candidate={candidate}, expected={expected}, actual={actual}"
        );
    }

    #[test]
    fn no_version_tags() {
        assert_score("兰亭序", "兰亭序", 0.0);
        assert_score("兰亭序", "晴天", 0.0);
    }

    #[test]
    fn same_explicit_version() {
        assert_score("兰亭序 (Live)", "兰亭序 (Live)", 1.0);
        assert_score("兰亭序 (Live)", "兰亭序 (现场版)", 1.0);
        assert_score("兰亭序 (Live)", "兰亭序 (Live Version)", 1.0);
    }

    #[test]
    fn different_version() {
        assert_score("兰亭序", "兰亭序 (Live)", -1.8);
        assert_score("兰亭序", "兰亭序 (Remix)", -2.0);
        assert_score("兰亭序", "兰亭序 (Demo)", -1.8);
        assert_score("兰亭序", "兰亭序 (女生版)", -1.2);
    }

    #[test]
    fn instrumental_version() {
        assert_score("兰亭序", "兰亭序 (伴奏)", -4.0);
        assert_score("兰亭序", "兰亭序 (Instrumental)", -4.0);
        assert_score("兰亭序 (伴奏)", "兰亭序 (Instrumental)", 1.0);
    }

    #[test]
    fn remaster_version() {
        assert_score("兰亭序", "兰亭序 (Remastered)", -0.2);
        assert_score("兰亭序 (重制版)", "兰亭序 (Remastered)", 1.0);
    }

    #[test]
    fn speed_version() {
        assert_score("兰亭序", "兰亭序 (加速版)", -2.5);
        assert_score("兰亭序", "兰亭序 (0.8x)", -2.5);
        assert_score("兰亭序 (0.8x)", "兰亭序 (0.8倍速)", 1.0);
        assert_score("兰亭序 (0.8x)", "兰亭序 (1.5x)", -4.0);
    }

    #[test]
    fn language_version() {
        assert_score("兰亭序", "兰亭序 (粤语版)", -3.0);
        assert_score("兰亭序 (国语版)", "兰亭序 (粤语版)", -4.0);
    }

    #[test]
    fn partial_version_match() {
        assert_score("兰亭序 (Live)", "兰亭序 (Live Remix)", -2.0);
    }

    #[test]
    fn version_conflict() {
        assert_score("兰亭序 (Live)", "兰亭序 (Remix)", -3.8);
    }

    #[test]
    fn maximum_penalty() {
        assert_score("兰亭序 (Live)", "兰亭序 (Remix 伴奏)", -4.0);
    }

    #[test]
    fn duplicate_tags() {
        assert_score("兰亭序 (Live)", "兰亭序 (Live 现场版)", 1.0);
    }
}
