#[derive(Debug, thiserror::Error)]
pub enum LyricError {
    #[error("所有歌词源都出现错误: {0}")]
    AllSourcesFailed(String),
}

#[derive(Debug, thiserror::Error)]
pub enum UtilError {
    #[error("无法获取系统数据目录")]
    DirError,

    #[error("文件不存在，请开启 Folia 切换至 Stage API 后重试")]
    FileMissing,

    #[error("配置界面出现错误，请重试或回报仓库")]
    ConfigError,
}

#[derive(Debug, thiserror::Error)]
pub enum Netease {
    #[error("Netease 不存在此歌手的信息")]
    NeteaseArtistError,

    #[error("Netease 没有匹配的歌曲信息")]
    NeteaseMatchFailed,

    #[error("Netease 歌曲信息获取失败，响应码错误 ({0})")]
    NeteaseSearchFailed(String),

    #[error("valid_indices is empty")]
    IndicesEmpty,

    #[error("Netease 歌曲信息获取失败，响应码错误 id: {0} ({1})")]
    NeteaseFetchFailed(u64, String),

    #[error("Netease 该歌曲无有效歌词（纯音乐或暂无歌词）id: {0}")]
    LyricsMissing(u64),

    #[error("eapi 请求失败: {0}")]
    EapiRequestFailed(String),
}

#[derive(Debug, thiserror::Error)]
pub enum LRCLib {
    #[error("LRCLib 请求错误: {0}")]
    CodeError(u16),

    #[error("LRCLib 不存在匹配的歌词")]
    MatchFailed,

    #[error("LRCLib 没有可用歌词: {0}")]
    LyricsMissing(String),

    #[error("LRCLib 没有可用的逐字或逐行歌词")]
    WordsnLineMissing,
}

#[derive(Debug, thiserror::Error)]
pub enum QQ {
    #[error("QQ 不存在此歌曲的信息")]
    TrackMissing,

    #[error("QQ 搜索错误")]
    SearchFailed,

    #[error("valid_indices is empty")]
    IndicesEmpty,

    #[error("QQ 没有匹配歌曲信息")]
    MatchedFailed,

    #[error("QQ 抓取歌词出错")]
    FetchFailed,

    #[error("QQ 解码出错")]
    DecryptFailed,

    #[error("QQ 匹配的歌曲没有歌词")]
    LyricMissing,
}
