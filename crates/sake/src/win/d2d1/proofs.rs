//! Direct2D の行列・色の規則の証明。曲線と三角関数の値は範囲外 (guest/d2dmath.golden の全てのビットの照合)。

use super::color::{Space, channel, clamped, converted};
use super::matrix::{inverse, invertible, sine_cosine};
use super::single::{Single, Trig};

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

/// 有限でない全ての角: 三角関数と剰余は、NaN なら符号と中身を保って静かにし、無限大なら不定値。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_trig_of_non_finite() {
    let angle = any();
    kani::assume(!angle.is_finite());
    let expected = if angle.is_nan() { angle.bits() | 0x40_0000 } else { 0xFFC0_0000 };
    let function = if kani::any() {
        Trig::Sin
    } else if kani::any() {
        Trig::Cos
    } else {
        Trig::Tan
    };
    assert_eq!(angle.trig(function).bits(), expected);
    assert_eq!(angle.remainder(any()).bits(), expected);
}

/// 直角の倍数の正弦と余弦は正確で、回転を重ねると (正弦, 余弦) が (余弦, -正弦) へ一つずつ進む (0 の符号は正)。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_right_angles() {
    let turns = [0.0f32, 90.0, 180.0, 270.0, 360.0].map(|angle| sine_cosine(Single::of(angle)));
    for pair in turns.windows(2) {
        let ((s0, c0), (s1, c1)) = (pair[0], pair[1]);
        assert_eq!(s1, c0);
        assert!(c1 == s0.negated() || (c1 == Single::ZERO && s0 == Single::ZERO));
    }
    assert_eq!(turns[0], turns[4]);
}

/// 対角でない要素が 0 で、対角の一つが 1 の全ての行列: 逆行列が得られるのは [`invertible`] のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_inverse_agrees_with_invertible() {
    let (value, zero, one) = (any(), Single::ZERO, Single::ONE);
    let matrix = if kani::any() { [value, zero, zero, one, zero, zero] } else { [one, zero, zero, value, zero, zero] };
    let answer = inverse(matrix);
    assert_eq!(answer.is_some(), invertible(matrix));
    // 0 と NaN には逆行列が無く、無限大と、逆数が収まる大きさの値にはある。
    if value.is_nan() || value.bits() << 1 == 0 {
        assert!(answer.is_none());
    }
    if !value.is_nan() && value.bits() & 0x7FFF_FFFF >= 0x0080_0000 {
        assert!(answer.is_some());
    }
}

/// 全ての番号と色: 一方でも sRGB と scRGB の他なら全て 0。同じ色空間ならそのまま。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_other_spaces_are_zero() {
    let (from, to): (u32, u32) = (kani::any(), kani::any());
    let known = |space: u32| space == 1 || space == 2;
    assert_eq!(Space::of(from).is_some(), known(from));
    let color = [any(), any(), any(), any()];
    kani::assume(from == to || !known(from) || !known(to));
    let answer = converted(from, to, color);
    if known(from) && known(to) {
        assert_eq!(answer, color);
    } else {
        assert_eq!(answer, [Single::ZERO; 4]);
    }
}

/// 全ての値: 収めた値は 0 から 1 の中にあり、中の値は変わらない。端とその外は、変換しても 0 か 1。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_channel_is_clamped() {
    let value = any();
    let float = f32::from_bits(value.bits());
    let kept = clamped(value);
    if float > 0.0 && float < 1.0 {
        assert_eq!(kept, value);
    } else {
        let end = if float >= 1.0 { Single::ONE } else { Single::ZERO };
        assert_eq!(kept, end);
        assert_eq!(channel(value, Space::Srgb, Space::Scrgb), end);
        assert_eq!(channel(value, Space::Scrgb, Space::Srgb), end);
    }
}
