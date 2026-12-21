use serde::de::Deserializer;
use serde::{Deserialize, Serialize};

// 避免网站返回了数字携带小数或null做补全
fn deserialize_f64_to_u64<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<f64>::deserialize(deserializer)?;
    Ok(val.map(|v| v.round() as u64))
}

/// LRCLib /api/v2/search 返回内容
#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct TrackDetails {
    pub id: u64,
    pub track_name: String,
    pub artist_name: String,
    pub album_name: String,
    #[serde(deserialize_with = "deserialize_f64_to_u64", default)]
    pub duration: Option<u64>,
    instrumental: bool,
    pub has_word_sync: bool,
    has_plain_lyrics: bool,
    has_synced_lyrics: bool,
    has_lyricsfile: bool,
}

/// LRCLib /api/get 返回内容
#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct LyricDetails {
    id: u64,
    pub name: String,
    track_name: String,
    artist_name: String,
    album_name: String,
    #[serde(deserialize_with = "deserialize_f64_to_u64", default)]
    duration: Option<u64>,
    pub instrumental: bool,
    has_word_sync: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    plain_lyrics: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    synced_lyrics: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lyricsfile: Option<String>,
}

/// StageAPI 约定 Navidrome 形式歌词接受方式
#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase", tag = "type")]
#[serde(rename = "navidrome")]
pub struct StageNavidromeLyricSource {
    pub structured_lyrics: Vec<StageNavidromeStructuredLyricLine>,
}

/// Navidrome 格式歌词
#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase", tag = "type")]
#[serde(rename = "navidrome")]
pub struct StageNavidromeStructuredLyricLine {
    pub start: i64,
    pub value: String,
}
