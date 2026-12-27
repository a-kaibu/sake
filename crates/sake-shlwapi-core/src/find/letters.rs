//! 字の働き、印の組、前の字の種類。


/// 字の働き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    /// 一つの重みを持ち、並びに依らない。
    Plain,
    /// 重みが無い (無視される)。
    Ignored,
    /// 前の字で変わる印。
    Mark(MarkGroup),
    /// 前の字に結合するか、二つ以上の重みに広がる。
    Loose,
}

/// 前の字で変わる印の組 (guest/strmark.c)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkGroup {
    /// 長音 (U+30FC と U+2015)。
    Long,
    /// 半角の長音 (U+FF70)。
    HalfLong,
    /// 繰り返し (U+309D・U+30FD・U+3031・U+3033・U+3035)。
    Repeat,
    /// 濁点の付いた繰り返し (U+309E・U+30FE・U+3032・U+3034)。
    Voiced,
    /// 漢字の繰り返し (U+3005・U+303B)。
    Ditto,
    /// U+30A0。
    Double,
    /// U+A015。
    Yi,
}

/// 印の前の字の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Before {
    /// かな (U+3041-3096、U+30A1-30FA、U+FF66-FF9D の半角の長音の他)。
    Kana,
    /// 長音と繰り返しの印が、書いた単位の仲間の字とも同じになる字 (ASCII の英数字と空白、日本語版の漢字 U+4E00-9FFF)。書いた単位は
    /// 大文字なら小文字で、他は自分 (印は前の字の主の重みだけを受け継ぐので、StrStr でも `Aー` は `Aa` と同じで `AA` と違う)。
    Base(u16),
    /// 長音と繰り返しの印が、印どうしだけで同じになる字 (`-`、U+3001、U+30FB、英語版の漢字)。
    Sign,
    /// 測っていない。
    Unmeasured,
}

/// 比べる字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Letter {
    /// 書いた字 (A の関数は 1 バイトか、先頭のバイトを上に置いた 2 バイト。W の関数は UTF-16 の単位)。
    pub code: u16,
    /// UTF-16 の単位 (A の関数は既定の ANSI コードページで写した単位)。
    pub unit: u16,
    /// 同じとみなす仲間のうち最も小さい単位。
    pub class: u16,
    /// 字の働き。
    pub weight: Weight,
    /// 印の前にあるときの種類 ([`Before::Base`] の値は、書いた単位の仲間)。
    pub before: Before,
}

/// 比べる列の、今の字の前までの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Previous {
    /// 字が無いか、印だけ。
    Start,
    /// 同じとみなした二つの字の種類。
    Letter(Before),
    /// 字の後の印 (その後ろの違う印は測っていない)。
    Marked,
}

/// 初めの字の選び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum First {
    /// 書いた字が同じ (StrStr)。
    Unit,
    /// 仲間が同じ (StrStrI・StrRStrI)。
    Class,
}

/// 印の単位の組。
///
/// # 契約
/// - 拒む: 印でなければ `None`
/// - 後: guest/strmark.c で前の字がかなのときに同じになった組 @kani(find_mark_groups)
#[must_use]
pub const fn mark_group(unit: u16) -> Option<MarkGroup> {
    Some(match unit {
        0x2015 | 0x30FC => MarkGroup::Long,
        0xFF70 => MarkGroup::HalfLong,
        0x3031 | 0x3033 | 0x3035 | 0x309D | 0x30FD => MarkGroup::Repeat,
        0x3032 | 0x3034 | 0x309E | 0x30FE => MarkGroup::Voiced,
        0x3005 | 0x303B => MarkGroup::Ditto,
        0x30A0 => MarkGroup::Double,
        0xA015 => MarkGroup::Yi,
        _ => return None,
    })
}

impl MarkGroup {
    /// かなでない字の後で、前の字と同じ重みになる組か。
    ///
    /// # 契約
    /// - 後: 長音 (全角と半角) と繰り返しなら真 @kani(find_mark_groups)
    #[must_use]
    pub const fn copies(self) -> bool {
        matches!(self, MarkGroup::Long | MarkGroup::HalfLong | MarkGroup::Repeat)
    }
}

/// 印の前の字 `unit` の種類 (`copied_ideographs` は、印が漢字の重みを受け継ぐ日本語版か)。
///
/// # 契約
/// - 後: [`Before`] の列挙子の書く範囲 @kani(find_mark_groups)
#[must_use]
pub const fn before(unit: u16, copied_ideographs: bool) -> Before {
    match unit {
        0x3041..=0x3096 | 0x30A1..=0x30FA | 0xFF66..=0xFF6F | 0xFF71..=0xFF9D => Before::Kana,
        0x20 | 0x30..=0x39 | 0x61..=0x7A => Before::Base(unit),
        0x41..=0x5A => Before::Base(unit | 0x20),
        0x4E00..=0x9FFF if copied_ideographs => Before::Base(unit),
        0x2D | 0x3001 | 0x30FB | 0x4E00..=0x9FFF => Before::Sign,
        _ => Before::Unmeasured,
    }
}
