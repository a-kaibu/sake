//! 文字のまとまりの組み立ての計算: 上がりと下がり、送り幅、字の間隔、まとまりの長さ。書体のファイルとゲストのメモリに触れない。

use crate::grains::Grain;
use crate::ink::is_bare;
use crate::place::Rise;
use crate::units::character;
use core::ops::Range;
use sake_num::{Absent, OrAbsent as _};

/// 描く一つのグリフ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    /// グリフの番号。
    pub glyph: u16,
    /// 送り幅 (字の間隔を除く)。
    pub advance: f32,
}

/// 書体の設計の寸法 (DWRITE_FONT_METRICS の並び) の、大きさ `size` での上がりと下がり。`gap` なら行の間を上がりに含める。
///
/// # 契約
/// - 後: 上がり (行の間を含む) と下がりは、設計の値に 大きさ / em の単位を掛けた値 @test(the_rise_grows_with_the_size) @test(sake::guests dwheight::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (計算するだけ)
#[must_use]
pub fn rise(metrics: [u16; 10], size: f32, gap: bool) -> Rise {
    let [unit, ascent, descent, between, ..] = metrics;
    let scaled = |units: f32| units * size / f32::from(unit);
    let between = if gap { f32::from(between.cast_signed()) } else { 0.0 };
    Rise { ascent: scaled(f32::from(ascent) + between), descent: scaled(f32::from(descent)) }
}

/// 送り幅を求める書体: em の単位の数と、太く模倣するか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Em {
    /// em の単位の数。
    pub unit: u16,
    /// 太く模倣するか。
    pub bold: bool,
}

impl Em {
    /// 設計の送り幅 `width` の、大きさ `size` での送り幅。太く模倣した書体は em の 1/50 の単位 (偶数へ丸める) だけ広い。
    ///
    /// # 契約
    /// - 後: (幅 + 太さの足し分) * 大きさ / em の単位 @test(a_simulated_bold_is_wider) @test(sake::guests dwbold::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (計算するだけ)
    #[must_use]
    pub fn advance(self, width: u16, size: f32) -> f32 {
        let unit = f32::from(self.unit);
        let bolder = if self.bold { (unit / 50.0).round_ties_even() } else { 0.0 };
        (f32::from(width) + bolder) * size / unit
    }
}

/// 組み替えたグリフごとの元の文字の数 `counts` に、前のグリフに入る文字 (`followers` は入る先のグリフの、組み替える前の番号に 1 を足した位置)
/// を足す。
///
/// # 契約
/// - 後: 文字を持つ範囲に `followers` のあるグリフは、その数だけ多い @test(followers_join_the_glyph_that_holds_them)
///
/// 篩型で絞らない: 数はどの並びでも (順に足すだけ)
pub fn follow<'a>(counts: impl IntoIterator<Item = &'a mut usize>, followers: &[usize]) {
    let mut seen = 0_usize;
    for count in counts {
        let end = seen.saturating_add(*count);
        *count = count.saturating_add(followers.iter().filter(|at| seen < **at && **at <= end).count());
        seen = end;
    }
}

/// 文字列 `text` の文字の並び。
///
/// # 契約
/// - 後: 初めからの順の文字 @test(the_points_are_the_characters_of_the_text)
///
/// 篩型で絞らない: 単位はどの並びでも (順に読むだけ)
#[must_use]
pub fn text_points(text: &[u16]) -> Vec<u32> {
    let (mut rest, mut points) = (text, Vec::new());
    while let Some((point, width)) = character(rest) {
        rest = rest.get(width..).absent_default(Absent::PastEnd);
        points.push(point);
    }
    points
}

/// `text` の初めから続く、字を描く文字の単位の数。
///
/// # 契約
/// - 後: 字を描かない文字の前までの単位の数 @test(the_drawn_run_stops_at_a_bare_character)
///
/// 篩型で絞らない: 単位はどの並びでも (順に読むだけ)
#[must_use]
pub fn drawn_units(text: &[u16]) -> usize {
    let mut stop = 0_usize;
    while let Some((_, width)) = text.get(stop..).and_then(character).filter(|(point, _)| !is_bare(*point)) {
        stop = stop.saturating_add(width);
    }
    stop
}

/// 字の間隔を含むまとまりの幅と、初めのグリフのずれ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    /// 字の間隔を含む幅。
    pub width: f32,
    /// まとまりの左の端からの、初めのグリフのずれ。
    pub shift: f32,
}

/// 送り幅 `advance` のまとまりに、間隔 `gaps` (前・後ろ・送り幅の最小) を足す。`backward` は右から読む向き。
///
/// # 契約
/// - 後: 幅は送り幅と最小の大きい方に前と後ろの間隔を足した値。ずれは読み始めの側の間隔と、最小まで広げた分の半分 @test(spacing_keeps_the_glyphs_centred)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
#[must_use]
pub fn spread(advance: f32, [leading, trailing, least]: [f32; 3], backward: bool) -> Spread {
    let before = if backward { trailing } else { leading };
    Spread { width: advance.max(least) + leading + trailing, shift: before + (advance.max(least) - advance) / 2.0 }
}

/// まとまり `grains` の単位の数の和。
///
/// # 契約
/// - 後: 単位の数の和 (16 ビットで頭打ち) @test(the_grains_of_a_range_cover_it)
///
/// 篩型で絞らない: まとまりはどの並びでも (足すだけ)
#[must_use]
pub fn units_in(grains: &[Grain]) -> u16 {
    grains.iter().fold(0_u16, |length, grain| length.saturating_add(grain.length))
}

/// 位置 `range` の始めから、始まりが範囲の終わりより前にあるまとまりの数。`grains` は範囲の始めから続くまとまり。
///
/// # 契約
/// - 後: 範囲を覆う初めのまとまりの数 @test(the_grains_of_a_range_cover_it)
///
/// 篩型で絞らない: 位置はどの値でも (順に足すだけ)
#[must_use]
pub fn grains_within(grains: &[Grain], range: Range<usize>) -> usize {
    let (mut count, mut at) = (0_usize, range.start);
    for grain in grains {
        if at >= range.end {
            break;
        }
        at = at.saturating_add(usize::from(grain.length));
        count = count.saturating_add(1);
    }
    count
}

#[cfg(test)]
mod tests;
