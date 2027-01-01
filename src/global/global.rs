use std::sync::LazyLock;

use crate::structs::lrc_format::UnifiedLines;
use crate::structs::stage_structs::StageLyricsClockRequest;

use aho_corasick::{AhoCorasick, AhoCorasickBuilder};
use arc_swap::ArcSwap;
use regex::Regex;

pub const TITLE_WEIGHT: f32 = 3.0;
pub const ARTIST_WEIGHT: f32 = 2.0;
pub const ALBUM_WEIGHT: f32 = 1.0;
pub const DURATION_SCALE: f32 = 10_000.0;
pub const MAX_DURATION_PENALTY: f32 = 3.0;

/// 无害关键词：先从标题中剔除，避免干扰后续的严格版本匹配
pub static HARMLESS_AC: LazyLock<AhoCorasick> = LazyLock::new(|| {
    AhoCorasickBuilder::new()
        .ascii_case_insensitive(true)
        .build([
            // 英文：无差异发行/版本标记
            "explicit",
            "clean",
            "original mix",
            "original version",
            "album version",
            "original",
            // 英文：合作/制作标注
            "featuring",
            "feat.",
            "feat",
            "ft.",
            "prod by",
            "prod.",
            "with",
            "vs.",
            // 英文：音质/载体/媒体无害标注
            "hi-res",
            "hires",
            "flac",
            "atmos",
            "dolby",
            "mv",
            "official",
            // 别名与翻译
            "翻译",
            "译名",
            "又名",
            "别名",
            "原名",
            "aka",
            // 中文：发行/音质/媒体无害标注
            "电影主题曲",
            "电视剧插曲",
            "片尾曲",
            "主题曲",
            "综艺",
            "专辑版",
            "原唱",
            "原版",
            "官方",
            "完整",
            "音频",
            "高音质",
            "无损",
            "杜比",
        ])
        .unwrap()
});

/// 显著改变歌曲性质的正则（英文使用单词边界 \b，中文/无空格词直接匹配）
pub static SIGNIFICANT_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = concat!(
        r"(?i)",
        // 1. 英文单词边界匹配
        r"\b(?:",
        // 基础版本类型
        r"ver\.?|version|edition|remix|live|acoustic|instrumental|inst\.?|cover|",
        r"extended\s*mix|radio\s*edit|edit|mix|dj|radio|extended|remaster(?:ed)?|unplugged|demo|",
        r"bootleg|mashup|mash-up|orchestral|symphony|stripped|karaoke|",
        r"deluxe|bonus|anniversary|mono|stereo|uncensored|censored|",
        // 电子/DJ 圈
        r"vip|dub|club|rework|flip|refix|intro|outro|",
        // 声乐与器乐
        r"a\s*cappella|acapella|piano|guitar|cello|violin|music\s*box|8-?bit|chiptune|",
        // 网络二创/抖音/B站常见
        r"sped\s*up|sped-up|slowed(?:\s*down)?|reverb|nightcore|daycore|",
        r"lo-?fi|8d|bass\s*boosted|pitch|",
        // 影视/动漫/游戏原声 (ACG)
        r"tv\s*size|tv\s*ver\.?|short|full|ost|bgm|theme|opening|op|ending|ed|insert|off\s*vocal|",
        // 重新录制或重新演唱
        r"re-?recorded|re-?recording|taylor['’]s\s*version|",
        // 通用倍速匹配（覆盖 0.5x, 0.75x, 0.8x, 1.1x, 1.25x, 1.5x, 2.0x 等）
        r"\d+(?:\.\d+)?x",
        r")\b",
        r"|",
        // 2. 中文及无空格分隔的关键词
        r"(?:",
        // 现场与翻唱
        r"现场版?|演唱会版?|翻唱|翻自|改编|填词|重制版?|重置|混音版?|",
        // 重新录制或重新演唱
        r"重生版|重录版?|重新录制版?|重新演唱版?|新版|",
        // 人声与伴奏
        r"伴奏|纯音乐|消音|人声版|清唱|阿卡贝拉|和声|念白|",
        // 乐器版
        r"钢琴版|吉他版|小提琴版|大提琴版|八音盒|尤克里里|萨克斯|二胡|古筝|笛子|吹奏|",
        // 音高与速度
        r"\d+(?:\.\d+)?倍速|慢速|快速|加速|减速|降速|倍速|慢放|快放|降调|升调|降key|升key|",
        // 语言与方言
        r"粤语版?|国语版?|英文版?|日文版?|韩文版?|台语版?|闽南语|方言版?|",
        // 唱法与风格
        r"dj热播|dj版?|电音|慢摇|车载|戏腔|烟嗓|女[声生]版?|男[声生]版?|",
        // 音质/母带/发行/剪辑
        r"母带|黑胶|单声道|立体声|修复版?|无损|片段|剪辑|加长|完整版|短版|",
        r"广播版|电台版|剧场版|电影版|片头|片尾|插曲",
        r")"
    );
    Regex::new(pattern).unwrap()
});

/// StageLyricsClockRequest 全局变量锁
pub static STAGE_LYRICS_CLOCK: LazyLock<ArcSwap<StageLyricsClockRequest>> =
    LazyLock::new(|| ArcSwap::from_pointee(StageLyricsClockRequest::default()));

/// StageLyricsClockRequest 全局变量锁
pub static UNIFIED_LRC_FORMAT: LazyLock<ArcSwap<Vec<UnifiedLines>>> =
    LazyLock::new(|| ArcSwap::from_pointee(Vec::new()));
