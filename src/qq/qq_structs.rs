use serde::Serialize;

// ---- QQ Mobile Search 数据结构开始 ----
#[derive(Debug, Serialize)]
pub struct MobileBody<T> {
    pub comm: MobileComm,
    pub requests: MobileRequest<T>,
}

#[derive(Debug, Serialize, Clone, Copy)]
pub struct MobileComm {
    pub ct: u8,
    pub cv: &'static str,
    pub v: &'static str,
    pub os_ver: &'static str,
    #[serde(rename = "phonetype")]
    pub phone_type: &'static str,
    pub rom: &'static str,
    #[serde(rename = "tmeAppID")]
    pub tme_app_id: &'static str,
    #[serde(rename = "nettype")]
    pub net_type: &'static str,
    pub udid: &'static str,
    pub uid: &'static str,
}

#[derive(Debug, Serialize)]
pub struct MobileRequest<T> {
    pub module: &'static str,
    pub method: &'static str,
    pub param: T,
}

#[derive(Debug, Serialize)]
pub struct MobileSearchParam {
    pub search_id: String,
    pub remoteplace: &'static str,
    pub query: String,
    pub search_type: u8,
    pub num_per_page: u32,
    pub page_num: u32,
    pub highlight: u8,
    pub nqc_flag: u8,
    pub page_id: u8,
    pub grp: u8,
}
// ---- QQ Mobile Search 数据结构结束 ----

// ---- QQ Mobile Fetch Lyric 数据结构 ----
#[derive(Debug, Serialize)]
pub struct MobileFetchParam {
    #[serde(rename = "albumName")]
    pub album_name: String,
    pub crypt: u8,
    pub ct: u8,
    pub cv: u16,
    pub interval: u64,
    pub lrc_t: u8,
    pub qrc: u8,
    pub qrc_t: u8,
    pub roma: u8,
    pub roma_t: u8,
    #[serde(rename = "singerName")]
    pub singer_name: String,
    #[serde(rename = "songID")]
    pub song_id: u64,
    #[serde(rename = "songName")]
    pub song_name: String,
    pub trans: u8,
    pub trans_t: u8,
    #[serde(rename = "type")]
    pub qq_param_type: u8,
}

#[derive(Debug, Clone)]
pub struct QQTrackDetails {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u128,
}
