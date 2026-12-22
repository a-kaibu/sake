//! Direct2D の行列・色の規則の証明。曲線と三角関数の値は範囲外 (guest/d2dmath.golden の全てのビットの照合)。

use super::color::{Level, Route, clamped};
use super::matrix::{invertible, sine_cosine};
use super::single::{REDUCTION, Single};
use sake_cpu::f80::F80;

fn any() -> Single {
    Single::from_bits(kani::any())
}

/// 全てのビットの並び: 種類の判定は IEEE の定義と同じで、符号の返しは符号のビットだけを変え、二度で元へ戻る。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_sign_and_class() {
    let bits: u32 = kani::any();
    let value = Single::from_bits(bits);
    assert_eq!(value.bits(), bits);
    let (exponent, fraction) = (bits >> 23 & 0xFF, bits & 0x7F_FFFF);
    assert_eq!(value.is_nan(), exponent == 0xFF && fraction != 0);
    assert_eq!(value.is_finite(), exponent != 0xFF);
    assert_eq!(value.is_zero(), exponent == 0 && fraction == 0);
    assert_eq!(value.negated().bits() ^ bits, 0x8000_0000);
    assert_eq!(value.negated().negated(), value);
}

/// 全ての値の組: 大小は IEEE の順序 (NaN とは順序が無い)。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_order() {
    let (a, b) = (any(), any());
    assert_eq!(a.below(b), f32::from_bits(a.bits()) < f32::from_bits(b.bits()));
}

/// 全ての値: 剰余が計算せずに答えるのは有限でない値だけで、NaN なら符号と中身を保って静かにし、無限大なら不定値。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_remainder_of_non_finite() {
    let angle = any();
    let expected = if angle.is_finite() {
        None
    } else if angle.is_nan() {
        Some(angle.bits() | 0x40_0000)
    } else {
        Some(0xFFC0_0000)
    };
    assert_eq!(angle.unsettled().map(Single::bits), expected);
}

/// 直角の倍数の正弦と余弦は正確で、回転を重ねると (正弦, 余弦) が (余弦, -正弦) へ一つずつ進む (0 の符号は正)。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_right_angles() {
    let turns = [0.0f32, 90.0, 180.0, 270.0, 0.0].map(|angle| sine_cosine(Single::of(angle)));
    for pair in turns.windows(2) {
        let ((s0, c0), (s1, c1)) = (pair[0], pair[1]);
        assert_eq!(s1, c0);
        assert!(c1 == s0.negated() || (c1 == Single::ZERO && s0 == Single::ZERO));
    }
}

/// 対角の一方が 1 の全ての対角行列: 0 と NaN には逆行列が無く、逆数が必ず収まる大きさ (正規化数から上、無限大も) にはある。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_invertible_diagonals() {
    let (value, zero, one) = (any(), Single::ZERO, Single::ONE);
    let matrix = if kani::any() { [value, zero, zero, one, zero, zero] } else { [one, zero, zero, value, zero, zero] };
    let answer = invertible(matrix);
    if value.is_nan() || value.bits() << 1 == 0 {
        assert!(!answer);
    }
    if !value.is_nan() && value.bits() & 0x7FFF_FFFF >= 0x0080_0000 {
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
    let float = f32::from_bits(value.bits());
    let expected = if float > 0.0 && float < 1.0 {
        Level::Inside(value)
    } else if float >= 1.0 {
        Level::End(Single::ONE)
    } else {
        Level::End(Single::ZERO)
    };
    assert_eq!(clamped(value), expected);
}

/// 三角関数の命令が受け付けない大きさ (2^63 以上) の全ての角: 簡約は二度までの FPREM1 で終わり、余りは受け付ける大きさになる。
#[kani::proof]
#[kani::unwind(2)]
fn d2d_huge_angles_reduce() {
    let angle = any();
    kani::assume(angle.is_finite() && angle.bits() & 0x7FFF_FFFF >= 0x5F00_0000);
    let first = F80::from_f32_bits(angle.bits()).value.remainder(REDUCTION, true);
    let last = if first.partial { first.value.value.remainder(REDUCTION, true) } else { first };
    assert!(!last.partial);
    assert!(last.value.value.exponent() < 0x3FFF + 63);
}
