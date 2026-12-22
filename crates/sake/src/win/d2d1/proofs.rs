//! Direct2D の行列・色の規則の証明。曲線と三角関数の値は範囲外 (guest/d2dmath.golden の全てのビットの照合)。

use super::color::{Level, Route, clamped};
use super::matrix::{invertible, leaning, sine_cosine};
use crate::win::real::Real;

fn any() -> Real {
    Real::from_bits(kani::any())
}

/// 直角の倍数の正弦と余弦は正確で、回転を重ねると (正弦, 余弦) が (余弦, -正弦) へ一つずつ進む (0 の符号は正)。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_right_angles() {
    let turns = [0.0, 90.0, 180.0, 270.0, 0.0].map(|angle| sine_cosine(Real::of(angle)));
    for pair in turns.windows(2) {
        let ((s0, c0), (s1, c1)) = (pair[0], pair[1]);
        assert_eq!(s1, c0);
        assert!(c1 == -s0 || (c1 == Real::ZERO && s0 == Real::ZERO));
    }
}

/// 対角の一方が 1 で他方が有限の全ての対角行列: 0 には逆行列が無く、逆数が必ず収まる大きさ (正規化数から上) にはある。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_invertible_diagonals() {
    let (value, zero, one) = (any(), Real::ZERO, Real::ONE);
    kani::assume(value.is_finite());
    let matrix = if kani::any() { [value, zero, zero, one, zero, zero] } else { [one, zero, zero, value, zero, zero] };
    let answer = invertible(matrix);
    if value.is_zero() {
        assert!(!answer);
    }
    if value.bits() & 0x7FFF_FFFF >= 0x0080_0000 {
        assert!(answer);
    }
}

/// 全ての番号の組: 変換できるのは両方が sRGB (1) か scRGB (2) のときだけで、同じならそのまま、向きは入れ替えると逆になる。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_color_routes() {
    let (from, to): (u32, u32) = (kani::any(), kani::any());
    let known = |space: u32| space == 1 || space == 2;
    let route = Route::between(from, to);
    assert_eq!(route.is_some(), known(from) && known(to));
    assert_eq!(route == Some(Route::Same), known(from) && from == to);
    assert_eq!(route == Some(Route::Decode), Route::between(to, from) == Some(Route::Encode));
    assert_eq!(route == Some(Route::Decode), from == 1 && to == 2);
}

/// 全ての値: 0 と 1 の間の値だけがそのまま曲線へ渡り、他 (NaN を含む) は 0 か 1 の端になる。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_channel_is_clamped() {
    let value = any();
    let expected = if Real::ZERO.below(value) && value.below(Real::ONE) {
        Level::Inside(value)
    } else if Real::ONE.at_most(value) {
        Level::End(Real::ONE)
    } else {
        Level::End(Real::ZERO)
    };
    assert_eq!(clamped(value), expected);
}

/// 原点 (どちらの符号の 0 でも) の周りの傾けは、全ての係数のビット列をそのまま要素に置いて移動を持たず、係数が 0 の傾けは、有限の全ての点の
/// 周りで何も動かさない。
#[kani::proof]
#[kani::unwind(7)]
fn d2d_leaning_fixes_its_center() {
    let (first, second, zero, one) = (any(), any(), Real::ZERO, Real::ONE);
    if first.is_zero() && second.is_zero() {
        let (along, down) = (any(), any());
        assert_eq!(leaning(along, down, first, second), [one, down, along, one, zero, zero]);
    }
    kani::assume(first.is_finite() && second.is_finite());
    let [m11, m12, m21, m22, dx, dy] = leaning(zero, zero, first, second);
    assert_eq!((m11, m22), (one, one));
    assert!(m12.is_zero() && m21.is_zero() && dx.is_zero() && dy.is_zero());
}
