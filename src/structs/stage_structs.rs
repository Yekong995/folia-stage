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
