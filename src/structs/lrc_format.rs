// 此文件包含整个项目统一标准化的歌词格式

#[derive(Debug, Clone, Default)]
pub struct UnifiedLines {
    pub start_ms: u128,
    pub line_duration: u128,
    pub words_by_words: Vec<UnifiedWords>,
}

#[derive(Debug, Clone, Default)]
pub struct UnifiedWords {
    pub words: String,
    pub start_ms: u128,
    pub words_duration: u128,
}
