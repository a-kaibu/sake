//! 元の範囲を描く先へ置き、変換を掛けた形から、装置の画素を元の画素へ戻す行列を作る
//! (guest/gdipdpr.golden・gdiprts.golden)。
//!
//! 元の範囲を描く先の長方形へ写す行列を作り、その行列が元の三つの角を写した点から行列を作り直し、世界の
//! 変換を掛けて逆にする。どの計算も単精度で、並びを変えると端の画素が変わる。

use sake_vector::real::Real;

use crate::matrix::Matrix;

/// 一つの向きの始まりと大きさ。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Side {
    /// 始まり。
    pub(crate) start: Real,
    /// 大きさ。負なら裏返る。
    pub(crate) length: Real,
}

/// 長方形の横と縦。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Area {
    /// 横。
    pub(crate) across: Side,
    /// 縦。
    pub(crate) down: Side,
}

/// 描く先の一つの向きの式 `装置 = 元 × scale + shift` (変換の前)。終わりは始まりに大きさを足した値で、
/// `shift` は終わりから引いて求める。
fn fitted(dest: Side, taken: Side) -> (Real, Real) {
    let (end, taken_end) = (dest.start + dest.length, taken.start + taken.length);
    let scale = (end - dest.start) / (taken_end - taken.start);
    (scale, end - scale * taken_end)
}

/// 装置の画素 (X, Y) の元の位置が `X × m11 + Y × m21 + dx` と `X × m12 + Y × m22 + dy` の行列
/// `[m11, m12, m21, m22, dx, dy]`。逆にできなければ `None`。
pub(crate) fn inverse(dest: Area, taken: Area, world: &Matrix) -> Option<[Real; 6]> {
    let (a, ex) = fitted(dest.across, taken.across);
    let (d, ey) = fitted(dest.down, taken.down);
    let (x, y, width, height) = (taken.across.start, taken.down.start, taken.across.length, taken.down.length);
    let (right, bottom) = (width + x, y + height);
    let at = |column: Real, row: Real| (column * a + ex, row * d + ey);
    let (near, along, below) = (at(x, y), at(right, y), at(x, bottom));
    // 三つの角から、元を世界へ写す行列を作る。
    let all = right * bottom - x * y;
    let area = all + ((Real::ZERO - height) * x - y * width);
    let per = Real::ONE / area;
    let m11 = ((Real::ZERO - height) * near.0 + height * along.0) * per;
    let m12 = ((Real::ZERO - height) * near.1 + height * along.1) * per;
    let m21 = (width * below.0 + (Real::ZERO - width) * near.0) * per;
    let m22 = (width * below.1 + (Real::ZERO - width) * near.1) * per;
    let (lean_along, lean_below) = ((Real::ZERO - x) * height, (Real::ZERO - y) * width);
    let dx = ((lean_along * along.0 + all * near.0) + lean_below * below.0) * per;
    let dy = ((lean_along * along.1 + all * near.1) + lean_below * below.1) * per;
    // 世界の変換を掛ける。
    let [w11, w12, w21, w22, wx, wy] = if world.is_identity() { Matrix::IDENTITY.elements() } else { world.elements() };
    let (m11, m12, m21, m22, dx, dy) = (
        m11 * w11 + m12 * w21,
        m11 * w12 + m12 * w22,
        m21 * w11 + m22 * w21,
        m21 * w12 + m22 * w22,
        (dx * w11 + dy * w21) + wx,
        (dx * w12 + dy * w22) + wy,
    );
    // 逆の行列。
    let determinant = m11 * m22 - m12 * m21;
    if determinant.is_zero() {
        return None;
    }
    let per = Real::ONE / determinant;
    Some([m22 * per, (Real::ZERO - m12) * per, (Real::ZERO - m21) * per, m11 * per, (m21 * dy - dx * m22) * per, (dx * m12 - m11 * dy) * per])
}

/// 単精度の数を、半分を足して切り下げる 16.16 にする。大きすぎるか数でなければ `None`。
pub(crate) fn sixteenths(value: Real) -> Option<i64> {
    let scaled = value * Real::of(65536.0) + Real::of(0.5);
    let held = scaled.below(Real::of(2.0e9)) && Real::of(-2.0e9).below(scaled);
    held.then(|| i64::from(scaled.floored()))
}
