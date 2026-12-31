//! 元の範囲の単位。画面の解像度 (96) の絵の、長さの単位の範囲を画素へ直す。

use sake_vector::real::Real;

#[cfg(test)]
mod tests;

/// 画素の単位の番号。
pub const PIXEL: u32 = 2;

/// 単位の指定の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// 画素の範囲。
    Pixels([Real; 4]),
    /// Windows が InvalidParameter にする番号。
    Invalid,
    /// 画素にすると割り切れない長さ。
    Uneven,
}

/// 単位 `unit` の範囲 `part` を画素の範囲にする。点は 1/72、インチは 1、文書は 1/300、ミリメートルは 1/25.4 インチ。
///
/// # 契約
/// - 後: 画素の単位はそのまま、世界と画面の単位と知らない番号は Invalid、長さの単位は 96 倍を単位の数で割り切れる時だけ画素 @proptest(sake_gdiplus_rules::paint::unit::tests::a_length_unit_scales_the_part_exactly)
#[must_use]
pub fn source_pixels(unit: u32, part: [Real; 4]) -> Source {
    let (numerator, denominator) = match unit {
        PIXEL => return Source::Pixels(part),
        3 => (4, 3),
        4 => (96, 1),
        5 => (8, 25),
        6 => (480, 127),
        _ => return Source::Invalid,
    };
    let (numerator, denominator) = (Real::from_int(numerator), Real::from_int(denominator));
    let mut pixels = part;
    for length in &mut pixels {
        let scaled = *length * numerator;
        let taken = scaled / denominator;
        if !(Real::from_int(taken.to_int().cast_signed()).equals(taken) && (taken * denominator).equals(scaled)) {
            return Source::Uneven;
        }
        *length = taken;
    }
    Source::Pixels(pixels)
}
