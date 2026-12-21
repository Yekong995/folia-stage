use std::sync::Arc;

use crate::lrclib::lrclib_structs::StageNeteaseLyricSource;
use serde::Serialize;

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

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CoverData {
    pub mime_type: String,
    pub data: String,
}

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
    pub cover: Option<Arc<CoverData>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position_ms: Option<u128>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused: Option<bool>,
}
