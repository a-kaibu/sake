//! 描き手の持つ、描画先の点の数の扱い。

use sake_d2d1_core::places::per_dip;
use sake_vector::real::Real;

/// 一インチの点の数 `dots` の、1 DIP の画素の数 (横)。
pub(super) fn dips(dots: [Real; 2]) -> Real {
    let [across, _] = per_dip(dots);
    across
}
