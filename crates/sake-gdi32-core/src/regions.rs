//! 領域の関数がゲストとやり取りするバイト列: RGNDATA の並びと大きさ、RECT、XFORM、並びの要素の番地。
//!
//! 規則は Windows 実機の出力 (guest/gdirgn.golden と guest/gdiclip.golden) で確かめる。ゲストを読み書きするのは `sake-gdi32` の `regions`。

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_raster::gdi::region::Area;

#[cfg(test)]
mod tests;

/// RGNDATAHEADER の大きさ。
const HEADER_LEN: u32 = 32;
/// RECT の大きさ。
const RECT_LEN: u32 = 16;

/// 矩形が `rects` 個の RGNDATA の大きさ。32 ビットに入らなければ `u32::MAX`。
///
/// # 契約
/// - 後: 見出し 32 バイトと矩形一つ 16 バイトの合計 @test(the_size_counts_the_header_and_the_rectangles)
#[must_use]
pub const fn data_len(rects: u32) -> u32 {
    HEADER_LEN.saturating_add(rects.saturating_mul(RECT_LEN))
}

/// RECT の 16 バイト。i32 に入らない座標は両端に潰す (領域の座標は i32 から来るが、ずらしで溢れうる)。
///
/// # 契約
/// - 後: 左・上・右・下の順のリトルエンディアンの 4 語 @test(a_rectangle_reads_back)
#[must_use]
pub fn rect_bytes(area: Area) -> [u8; 16] {
    let [a, b, c, d] = i32::clamped(area.left).to_le_bytes();
    let [e, f, g, h] = i32::clamped(area.top).to_le_bytes();
    let [i, j, k, l] = i32::clamped(area.right).to_le_bytes();
    let [m, n, o, p] = i32::clamped(area.bottom).to_le_bytes();
    [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p]
}

/// 矩形の並び `areas` と囲む矩形 `bound` の RGNDATA。
///
/// # 契約
/// - 後: 見出し (大きさ 32・種類 1・数・矩形の並びだけのバイト数・囲む矩形) と、並びの順の RECT @test(the_data_holds_the_header_and_every_rectangle)
#[must_use]
pub fn region_data(areas: &[Area], bound: Area) -> Vec<u8> {
    let rects = u32::clamped(areas.len());
    let mut bytes = Vec::new();
    // nRgnSize は矩形の並びだけの大きさ (見出しを入れない — guest/gdirgn.golden の hdr)。
    for word in [HEADER_LEN, 1, rects, rects.saturating_mul(RECT_LEN)] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&rect_bytes(bound));
    for area in areas {
        bytes.extend_from_slice(&rect_bytes(*area));
    }
    bytes
}

/// RGNDATAHEADER の矩形の数 (3 語目)。
///
/// # 契約
/// - 後: バイト 8 から 11 のリトルエンディアンの値 @test(the_count_is_the_third_word)
#[must_use]
pub fn header_rects(header: &[u8; 32]) -> u32 {
    header.as_chunks::<4>().0.get(2).map(|word| u32::from_le_bytes(*word)).absent(Absent::PastEnd, 0)
}

/// XFORM の 24 バイトが単位行列 (eM11 = eM22 = 1、他は 0) か。
///
/// # 契約
/// - 後: 六つの f32 が 1・0・0・1・0・0 と等しければ真 (-0 は 0 と等しい) @test(only_the_identity_passes)
#[must_use]
pub fn is_identity(xform: &[u8; 24]) -> bool {
    xform.as_chunks::<4>().0.iter().map(|word| f32::from_le_bytes(*word)).eq([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
}

/// 番地 `base` から `stride` バイトおきの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Array {
    /// 始めの番地。
    pub base: u32,
    /// 要素一つのバイト数。
    pub stride: u32,
}

/// 並び `array` の `index` 番目の番地。32 ビットで折り返す。
///
/// # 契約
/// - 後: `base + index * stride` の 2^32 で割った余り @test(an_element_address_wraps)
#[must_use]
pub const fn element(array: Array, index: u32) -> u32 {
    array.base.wrapping_add(index.wrapping_mul(array.stride))
}
