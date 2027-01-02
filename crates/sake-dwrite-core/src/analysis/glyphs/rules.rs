//! GetGlyphs が文字のまとまりと、単位とグリフの性質を決める規則。
//!
//! Windows 実機 (guest/dwgly.golden と docs/measured/dwrite.md) に一致する: 結合する記号 (Unicode の M) と ZWJ は前のまとまりに入り、
//! 他の文字はまとまりを始める。幅を持たない字の一覧の字は空白のグリフになる。

use sake_num::{Absent, OrAbsent as _};

use crate::units::is_selector;

include!(concat!(env!("OUT_DIR"), "/mark_table.rs"));
include!(concat!(env!("OUT_DIR"), "/mirror_table.rs"));

/// ZERO WIDTH JOINER。
const JOINER: u32 = 0x200D;

/// 文字 `point` が前のまとまりに入るか。
///
/// # 契約
/// - 後: 結合する記号か ZWJ なら真 @test(tests::marks_and_the_joiner_attach)
#[must_use]
pub fn attaches(point: u32) -> bool {
    let after = MARKS.partition_point(|(first, _)| *first <= point);
    point == JOINER || after.checked_sub(1).and_then(|at| MARKS.get(at)).is_some_and(|(_, last)| point <= *last)
}

/// 文字 `point` が空白のグリフになる、幅を持たない字か。
///
/// # 契約
/// - 後: 測った一覧の字だけが真 @test(tests::the_listed_characters_have_no_width)
#[must_use]
pub const fn widthless(point: u32) -> bool {
    matches!(point, 0x34F | 0x61C | 0x180B..=0x180E | 0x200B..=0x200F | 0xFEFF)
}

/// 空白の類 (Unicode の White_Space) の字か。
///
/// # 契約
/// - 後: White_Space の字だけが真 @test(tests::white_space_is_justified_as_blank)
#[must_use]
pub const fn white(point: u32) -> bool {
    matches!(point, 0x9..=0xD | 0x20 | 0x85 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000)
}

/// 右から左の並びで `point` の代わりに使う鏡の字。鏡の字の無い文字はそのまま。
///
/// # 契約
/// - 後: BidiMirroring.txt の組の相手か `point` @test(tests::brackets_are_mirrored)
#[must_use]
pub fn mirrored(point: u32) -> u32 {
    MIRRORS.binary_search_by_key(&point, |(own, _)| *own).ok().and_then(|at| MIRRORS.get(at)).map(|(_, other)| *other).absent(Absent::NotFound, point)
}

/// 組み替えた後の一つのグリフが持つ文字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    /// 持つ文字の初めの番号 (文字の並びの中)。
    pub first: usize,
    /// 持つ文字の数。
    pub count: usize,
}

/// 一つのグリフの性質。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Traits {
    /// まとまりの初めのグリフか。
    pub starts: bool,
    /// 幅を持たない字のグリフか。
    pub widthless: bool,
    /// 書体が結合する記号とするグリフか。
    pub mark: bool,
    /// 初めの文字が空白の類か。
    pub white: bool,
    /// 合成した文字の数。異体字の選択は数えない。
    pub composed: u16,
}

/// DWRITE_SHAPING_GLYPH_PROPERTIES の語。
///
/// 下の 4 ビットは両端揃えの分類 (2 は字、4 は空白)、続く 3 ビットはまとまりの初め、結合する記号、幅を持たない印、上の 8 ビットは
/// グリフに合成した文字の数。
///
/// # 契約
/// - 後: まとまりの初めで幅を持つグリフだけが両端揃えの分類を持つ @test(tests::the_glyph_word_follows_the_traits)
#[must_use]
pub fn glyph_word(traits: Traits) -> u16 {
    let justification = if !traits.starts || traits.widthless { 0 } else if traits.white { 4 } else { 2 };
    let flags = u16::from(traits.starts) << 4 | u16::from(traits.mark) << 5 | u16::from(traits.mark || traits.widthless) << 6;
    (traits.composed << 8) | flags | justification
}

/// まとまり `cluster` の初めの文字 `first` を持つグリフの番号。グリフの並び `held` のうち、初めの文字を持つ一つ。
///
/// # 契約
/// - 後: `first` を持つ範囲のグリフの番号。無ければ 0 @test(tests::a_cluster_maps_to_the_glyph_that_holds_its_first_character)
#[must_use]
pub fn glyph_holding(held: &[Held], first: usize) -> usize {
    held.iter().position(|Held { first: start, count }| *start <= first && first < start.saturating_add(*count)).absent(Absent::NotFound, 0)
}

/// 文字の並び `points` の単位ごとの性質の語 (DWRITE_SHAPING_TEXT_PROPERTIES)。`last` はその文字がグリフの持つ最後の文字か。
///
/// 下の 1 ビットは単独で組めること (空白)、4 のビットは後ろで組み替えを区切れること。単位が 2 つの文字は初めの単位が 0。
///
/// # 契約
/// - 後: グリフの持つ最後の文字の最後の単位だけが 4 を持ち、U+0020 は 1 も持つ @test(tests::only_the_last_unit_of_a_glyph_may_break)
#[must_use]
pub fn unit_words(points: &[u32], last: &[bool]) -> Vec<u16> {
    let mut words = Vec::new();
    for (point, last) in points.iter().zip(last) {
        if *point > 0xFFFF {
            words.push(0);
        }
        words.push(if *last { 4 | u16::from(*point == 0x20) } else { 0 });
    }
    words
}

/// グリフごとの合成した文字の数 `composed` のとおりに文字の並び `points` を分けた、グリフごとの最後の単位の位置。異体字の選択は前のグリフに
/// 入る。
///
/// # 契約
/// - 後: 文字の尽きた後のグリフには位置が無い @test(tests::the_units_of_each_glyph_follow_the_composed_counts)
#[must_use]
pub fn last_units(points: &[u32], composed: &[u16]) -> Vec<Option<usize>> {
    let (mut at, mut unit, mut found) = (0_usize, 0_usize, Vec::with_capacity(composed.len()));
    for count in composed {
        let mut taken = 0_u16;
        let mut last = None;
        while let Some(point) = points.get(at) {
            if taken >= *count && !is_selector(*point) {
                break;
            }
            taken = taken.saturating_add(u16::from(!is_selector(*point)));
            unit = unit.saturating_add(if *point > 0xFFFF { 2 } else { 1 });
            last = unit.checked_sub(1);
            at = at.saturating_add(1);
        }
        found.push(last);
    }
    found
}
