//! 整数でない位置と大きさの `GdipDrawImageRect` の置き方 (恒等の変換。guest/gdipfr.golden)。
//!
//! 指定した始まりと長さを、そのまま軸に沿った対応の始まりと長さにする。

#[cfg(test)]
mod tests;

use sake_geom::Size;
use sake_vector::real::Real;

use crate::paint::sample::Laid;

/// 長方形 `[x, y, 幅, 高さ]` を置く横と縦の始まりと長さ。大きさが正でなければ `None`。
///
/// # 契約
/// - 後: 大きさが正の時だけ、指定した値のまま @proptest(sake_gdiplus_rules::paint::fraction::tests::a_rectangle_is_laid_as_given)
#[must_use]
pub fn laid_exact([x, y, width, height]: [Real; 4]) -> Option<[Laid; 2]> {
    (Real::ZERO.below(width) && Real::ZERO.below(height)).then_some([Laid { start: x, length: width }, Laid { start: y, length: height }])
}

/// 長さ `[幅, 高さ]` が、どちらも元の大きさの半分以上か。双線形でこれより小さく縮める形は記録と合わない。
///
/// # 契約
/// - 後: 半分より短い向きがあれば偽 @proptest(sake_gdiplus_rules::paint::fraction::tests::half_of_the_source_is_the_least)
#[must_use]
pub fn at_least_half([width, height]: [Real; 2], source: Size<u32>) -> bool {
    let enough = |length: Real, source: u32| !(length + length).below(Real::from_int(source.cast_signed()));
    enough(width, source.width) && enough(height, source.height)
}
