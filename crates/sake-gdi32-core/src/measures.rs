//! 画素の数え方と、座標と色の小さな計算。

use sake_geom::{Point, Size};
use sake_num::host_len;
use sake_raster::color::Rgb;

use crate::surface::Depth;

#[cfg(test)]
mod tests;

/// 幅と高さの画素の数。
///
/// # 契約
/// - 後: 幅 × 高さ (溢れれば上限で飽和) @test(pixels_are_counted)
#[must_use]
pub fn pixel_count(size: Size<u32>) -> usize {
    host_len(size.width.saturating_mul(size.height))
}

/// 矩形の内の画素 `at` の、左上 `from` からの位置。
///
/// # 契約
/// - 拒む: 左か上に外れれば `None` @test(an_offset_undoes_the_corner)
#[must_use]
pub fn offset_from(at: Point<u32>, from: Point<i64>) -> Option<(u32, u32)> {
    let inside = |at: u32, from: i64| u32::try_from(i64::from(at).wrapping_sub(from)).ok();
    inside(at.x, from.x).zip(inside(at.y, from.y))
}

/// 反対向きのずれ。
///
/// # 契約
/// - 後: 二度で元に戻る @test(backwards_twice_is_the_same)
#[must_use]
pub const fn backwards(by: Point<i64>) -> Point<i64> {
    Point { x: by.x.wrapping_neg(), y: by.y.wrapping_neg() }
}

/// 論理の点 `at` を `by` だけずらした装置の点。
///
/// # 契約
/// - 後: 和 (溢れれば飽和) @test(a_displacement_adds)
#[must_use]
pub fn displaced(at: Point<i32>, by: Point<i64>) -> Point<i64> {
    Point { x: i64::from(at.x).saturating_add(by.x), y: i64::from(at.y).saturating_add(by.y) }
}

/// 色 `color` と `mask` の、色の成分ごとの排他的論理和。
///
/// # 契約
/// - 後: 二度で元に戻る @test(inverting_twice_is_the_same)
#[must_use]
pub const fn inverted(color: Rgb, mask: Rgb) -> Rgb {
    Rgb { red: color.red ^ mask.red, green: color.green ^ mask.green, blue: color.blue ^ mask.blue }
}

/// 深さ `depth` の色表の番号の数。
///
/// # 契約
/// - 拒む: 番号でない深さ (8 ビットより多い) は `None` @test(only_indexed_depths_have_a_table)
#[must_use]
pub fn table_colors(depth: Depth) -> Option<u32> {
    (depth.bits() <= 8).then(|| 1u32 << depth.bits())
}

/// 色表の番号の範囲 `entries` の RGBQUAD のバイト数。
///
/// # 契約
/// - 後: 番号一つが 4 バイト (逆向きの範囲は 0) @test(four_bytes_for_each_entry)
#[must_use]
pub fn entry_bytes(entries: core::ops::Range<usize>) -> usize {
    entries.len().saturating_mul(4)
}

/// 語の上の 16 ビット。
///
/// # 契約
/// - 後: [`low_word`] と合わせて元の語 @test(the_halves_make_the_word)
#[must_use]
pub const fn high_word(word: u32) -> u16 {
    let [_, _, low, high] = word.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 語の下の 16 ビット。
///
/// # 契約
/// - 後: [`high_word`] と合わせて元の語 @test(the_halves_make_the_word)
#[must_use]
pub const fn low_word(word: u32) -> u16 {
    let [low, high, _, _] = word.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// ロケールの番号の、言語の主な番号 (下の 10 ビット)。
///
/// # 契約
/// - 後: 下の 10 ビット @test(the_primary_language_is_ten_bits)
#[must_use]
pub const fn primary_language(locale: u32) -> u16 {
    low_word(locale) & 0x3FF
}
