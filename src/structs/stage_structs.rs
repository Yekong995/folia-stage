use serde::{Deserialize, Serialize};

use crate::structs::lrc_format::UnifiedLines;

/// connection.json 内固定变量
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageApi {
    pub base_url: String,
    pub token: String,
}

/// Folia Cover 处理
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CoverData {
    pub mime_type: String,
    pub data: String,
}

/// Folia /stage/lyrics/clock 接口请求体
#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct StageLyricsClockRequest {
    pub position_ms: u128,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration_ms: Option<u128>,
}

/// Folia /stage/lyrics 接口请求体
#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct StageLyricsRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lyric_source: Option<StageNeteaseLyricSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u128>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<CoverData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position_ms: Option<u128>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused: Option<bool>,
}

/// StageAPI 约定歌词接受方式
#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct StageNeteaseLyricSource {
    #[serde(rename = "type")]
    pub source_type: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yrc: Option<StageNeteaseLyricBranch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lrc: Option<StageNeteaseLyricBranch>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct StageNeteaseLyricBranch {
    pub lyric: String,
}

impl StageNeteaseLyricSource {
    pub fn from_yrc(lyric: String) -> Self {
        Self {
            source_type: "netease",
            yrc: Some(StageNeteaseLyricBranch { lyric }),
            lrc: None,
        }
    }

    pub fn from_lrc(lyric: String) -> Self {
        Self {
            source_type: "netease",
            yrc: None,
            lrc: Some(StageNeteaseLyricBranch { lyric }),
        }
    }

    pub fn from_unified(unified_lrc: Vec<UnifiedLines>) -> Self {
        let mut lyric: Vec<String> = Vec::new();
        for i in unified_lrc {
            let mut lines = format!("[{},{}]", i.start_ms, i.line_duration);
            for word in i.words_by_words {
                let tmp = format!(
                    "({},{},0){}",
                    word.start_ms, word.words_duration, word.words
                );
                lines.push_str(&tmp);
            }
            lyric.push(lines);
        }
        let lyric = lyric.join("\n");

        Self {
            source_type: "netease",
            yrc: Some(StageNeteaseLyricBranch { lyric }),
            lrc: None,
        }
    }
}
