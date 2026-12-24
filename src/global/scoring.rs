use std::collections::HashSet;

use crate::extract_version_tags;

const VERSION_MATCH_BONUS: f32 = 1.0;
const MAX_VERSION_PENALTY: f32 = 4.0;

pub fn version_tags(title: &str) -> HashSet<VersionTag> {
    extract_version_tags(title)
        .into_iter()
        .filter(|tag| !matches!(tag.as_str(), "ver" | "ver." | "version" | "edition"))
        .map(VersionTag::from_tag)
        .collect()
}

pub fn version_score(target: &HashSet<VersionTag>, candidate: &HashSet<VersionTag>) -> f32 {
    // 没有版本信息不能作为版本匹配成功的依据
    if target.is_empty() && candidate.is_empty() {
        return 0.0;
    }

    // 明确且完全相同的版本标签
    if target == candidate {
        return VERSION_MATCH_BONUS;
    }

    // 只计算双方存在差异的标签
    let penalty: f32 = target
        .symmetric_difference(candidate)
        .map(VersionTag::penalty)
        .sum();

    -penalty.min(MAX_VERSION_PENALTY)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum VersionTag {
    // 演唱形式
    Live,
    Cover,
    Acoustic,
    Acapella,
    Demo,

    // 人声
    Instrumental,
    Female,
    Male,

    // 编曲及混音
    Remix,
    InstrumentalArrangement,
    Arrangement,

    // 音速及音调
    SpedUp,
    Slowed,
    PitchShift,
    Speed(String),

    // 歌曲长度及结构
    Short,
    Extended,

    // 语言
    Mandarin,
    Cantonese,
    Japanese,
    English,
    Korean,
    Taiwanese,
    Minnan,
    Dialect,

    // 母带及发行版本
    Remaster,
    Stereo,
    Mono,
    Vinyl,

    // 重录制版本
    ReRecorded,

    // 已识别但尚未分类的标签
    Other(String),
}

impl VersionTag {
    pub fn from_tag(tag: String) -> Self {
        match tag.as_str() {
            // 现场演唱
            "live" | "现场" | "现场版" | "演唱会" | "演唱会版" => Self::Live,

            // 翻唱
            "cover" | "翻唱" | "翻自" => Self::Cover,

            // 不插电
            "acoustic" | "unplugged" => Self::Acoustic,

            // 清唱
            "acappella" | "acapella" | "清唱" | "阿卡贝拉" => Self::Acapella,

            "demo" => Self::Demo,

            // 伴奏及无主唱版本
            "instrumental" | "inst" | "inst." | "offvocal" | "karaoke" | "伴奏" | "纯音乐"
            | "消音" => Self::Instrumental,

            // 男女声
            "女声" | "女声版" | "女生" | "女生版" => Self::Female,
            "男声" | "男声版" | "男生" | "男生版" => Self::Male,

            // 混音
            "remix" | "混音" | "混音版" | "dj" | "dj版" | "dj热播" | "rework" | "bootleg" => {
                Self::Remix
            }

            // 乐器改编
            "piano" | "钢琴版" | "guitar" | "吉他版" | "violin" | "小提琴版" | "cello"
            | "大提琴版" | "musicbox" | "八音盒" | "尤克里里" | "萨克斯" | "二胡" | "古筝"
            | "笛子" | "orchestral" | "symphony" => Self::InstrumentalArrangement,

            // 改编
            "改编" | "stripped" => Self::Arrangement,

            // 加速
            "spedup" | "sped-up" | "加速" | "快速" | "快放" | "nightcore" => Self::SpedUp,

            // 减速
            "slowed" | "sloweddown" | "慢速" | "慢放" | "减速" | "降速" | "daycore" => {
                Self::Slowed
            }

            // 音调
            "pitch" | "降调" | "升调" | "降key" | "升key" => Self::PitchShift,

            // 短版本
            "short" | "tvsize" | "tvver" | "tvver." | "radioedit" | "片段" | "剪辑" | "短版"
            | "广播版" | "电台版" => Self::Short,

            // 加长版本
            "extended" | "extendedmix" | "加长" => Self::Extended,

            // 重录制版本
            "重生版" | "重录" | "重录版" | "重新录制" | "重新录制版" | "重新演唱"
            | "重新演唱版" | "新版" | "rerecorded" | "re-recorded" | "rerecording"
            | "re-recording" | "taylor'sversion" | "taylor’sversion" => Self::ReRecorded,

            // 语言
            "国语" | "国语版" => Self::Mandarin,
            "粤语" | "粤语版" => Self::Cantonese,
            "日文" | "日文版" => Self::Japanese,
            "英文" | "英文版" => Self::English,
            "韩文" | "韩文版" => Self::Korean,
            "台语" | "台语版" => Self::Taiwanese,
            "闽南语" => Self::Minnan,
            "方言" | "方言版" => Self::Dialect,

            // 母带
            "remaster" | "remastered" | "重制" | "重制版" | "修复" | "修复版" | "母带" => {
                Self::Remaster
            }

            "stereo" | "立体声" => Self::Stereo,
            "mono" | "单声道" => Self::Mono,
            "黑胶" => Self::Vinyl,

            // 数字倍速
            value if value.ends_with('x') || value.ends_with("倍速") => {
                let speed = value.trim_end_matches('x').trim_end_matches("倍速");

                if let Ok(speed) = speed.parse::<f32>() {
                    Self::Speed(speed.to_string())
                } else {
                    Self::Other(tag)
                }
            }

            _ => Self::Other(tag),
        }
    }

    pub fn penalty(&self) -> f32 {
        match self {
            // 母带和发行差异，通常不影响歌词
            Self::Remaster | Self::Stereo | Self::Mono | Self::Vinyl => 0.2,

            // 编曲差异
            Self::Acoustic | Self::InstrumentalArrangement | Self::Arrangement => 0.8,

            // 演唱者或唱法差异
            Self::Cover | Self::Female | Self::Male => 1.2,

            // 现场演唱和样带
            Self::Live | Self::Demo => 1.8,

            // 重唱版本
            Self::ReRecorded => 1.2,

            // 混音、清唱
            Self::Remix | Self::Acapella => 2.0,

            // 音调差异
            Self::PitchShift => 0.8,

            // 速度差异
            Self::SpedUp | Self::Slowed | Self::Speed(_) => 2.5,

            // 歌曲结构差异
            Self::Short | Self::Extended => 3.0,

            // 歌词语言差异
            Self::Mandarin
            | Self::Cantonese
            | Self::Japanese
            | Self::English
            | Self::Korean
            | Self::Taiwanese
            | Self::Minnan
            | Self::Dialect => 3.0,

            // 无主唱版本
            Self::Instrumental => 4.0,

            // 尚未分类的版本标签
            Self::Other(_) => 0.5,
        }
    }
}
