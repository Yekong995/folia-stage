use serde::Serialize;

/// 解析网易搜索结果构建成方便调用的结构
#[derive(Serialize, Clone)]
pub struct NeteaseTrackDetails {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u128,
}
