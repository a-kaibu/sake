//! 行を区切る文字の種類。表は Windows 実機の guest/gdiprun.golden から build/runs.rs が作る。

use super::{GLUE, SPACE};

/// 文字の種類。名前は代わりの字による。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum Kind {
    /// 英字など。
    Latin,
    /// ギリシャ文字のうち、日本語の文字集合に無い字。
    Greek,
    /// キリル文字のうち、日本語の文字集合に無い字。
    Cyrillic,
    /// アルメニア文字。
    Armenian,
    /// グルジア文字。
    Georgian,
    /// オガム文字。
    Ogham,
    /// ルーン文字。
    Runic,
    /// 平仮名。
    Hiragana,
    /// 片仮名 (半角も)。
    Katakana,
    /// 漢字。
    Ideograph,
    /// 全角の英字と、囲んだ漢字など。
    Wide,
    /// 注音の字。
    Bopomofo,
    /// ハングル。
    Hangul,
    /// 彝文字。
    Yi,
    /// 私用の字。
    Private,
    /// 半角の濁点と半濁点。
    VoicedMark,
    /// U+2014。
    Dash,
    /// U+2013。
    EnDash,
    /// U+2002。
    EnSpace,
    /// U+2003。
    EmSpace,
    /// U+2009。
    ThinSpace,
    /// U+3000。
    WideSpace,
    /// 改行しない空白。
    Glue,
}

/// 一字の、行の区切り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum Script {
    /// 前の字と違う種類なら区切る。
    Of(Kind),
    /// 区切らない。
    Neutral,
}

/// 同じ種類の字の範囲。
struct Range {
    /// 初めの字。
    first: u16,
    /// 終わりの字。
    last: u16,
    /// 区切り方。
    script: Script,
}

include!(concat!(env!("OUT_DIR"), "/runs_table.rs"));

impl Script {
    /// 種類 `open` の字の並びの後ろにこの字を置くとき、区切って始まる種類。
    ///
    /// # 契約
    /// - 拒む: 区切らなければ `None`
    /// - 後: どの種類とも続く字と、同じ種類の字は区切らない @kani(gdiplus_text_scripts) @test(sake::guests gdiprun::the_default_host_matches_windows)
    pub(super) fn starts(self, open: Kind) -> Option<Kind> {
        match self {
            Script::Of(kind) if kind != open => Some(kind),
            Script::Of(_) | Script::Neutral => None,
        }
    }
}

/// 字 `unit` の区切り方。
///
/// # 契約
/// - 拒む: 測っていない字なら `None`
/// - 後: 空白は区切らず、改行しない空白は一つの種類、他は字を含む範囲の区切り方 @test(sake::guests gdiprun::the_default_host_matches_windows) @test(sake::guests gdippace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はゲストの値でどの値でも
#[flux_rs::spec(fn(u16) -> Option<Script>)]
pub(super) fn script_of(unit: u16) -> Option<Script> {
    match unit {
        SPACE => return Some(Script::Neutral),
        GLUE => return Some(Script::Of(Kind::Glue)),
        _ => {}
    }
    let at = RANGES.partition_point(|range| range.last < unit);
    match RANGES.get(at) {
        Some(range) if range.first <= unit => Some(range.script),
        Some(_) | None => None,
    }
}
