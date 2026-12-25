//! NaN になった四則の答え (`settle`) の、全てのビット列についての性質。

use super::{INDEFINITE, QUIET, Real, settle};

/// 答えが NaN なら、初めの NaN のオペランドを静かにした数か不定値で、必ず静かな NaN。答えが NaN でなければそのまま。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_nan_operands() {
    let (a, b, result) = (Real(kani::any()), Real(kani::any()), f32::from_bits(kani::any()));
    let settled = settle(a, b, result);
    let (first, second) = (f32::from_bits(a.0).is_nan(), f32::from_bits(b.0).is_nan());
    if !result.is_nan() {
        assert!(settled.0 == result.to_bits());
        return;
    }
    assert!(f32::from_bits(settled.0).is_nan() && settled.0 & QUIET != 0);
    if first {
        assert!(settled.0 | QUIET == a.0 | QUIET);
    } else if second {
        assert!(settled.0 | QUIET == b.0 | QUIET);
    } else {
        assert!(settled == INDEFINITE);
    }
}

/// 全てのビット列: 種類の判定は IEEE の定義と同じで、符号を変えると符号のビットだけが変わり、余りを計算せずに答えるのは
/// 有限でない数だけ (NaN は静かにした数、無限大は不定値)。
#[kani::proof]
#[kani::unwind(1)]
fn real_classes() {
    let bits: u32 = kani::any();
    let value = Real(bits);
    let (exponent, fraction) = (bits >> 23 & 0xFF, bits & 0x7F_FFFF);
    assert_eq!(value.is_finite(), exponent != 0xFF);
    assert_eq!(value.is_zero(), exponent == 0 && fraction == 0);
    assert_eq!(value.minus().bits() ^ bits, 0x8000_0000);
    let expected = match (exponent, fraction) {
        (0xFF, 0) => Some(INDEFINITE),
        (0xFF, _) => Some(Real(bits | QUIET)),
        _ => None,
    };
    assert_eq!(value.unsettled(), expected);
}

/// 全てのビット列: 三角関数を計算せずに答えるのは、無限大 (不定値)・NaN (静かにした数)・0 (同じ符号の 0 と 1) だけ。
#[kani::proof]
#[kani::unwind(1)]
fn real_plain_angles() {
    let bits: u32 = kani::any();
    let expected = match bits & 0x7FFF_FFFF {
        0 => Some((Real(bits), Real::ONE)),
        0x7F80_0000 => Some((INDEFINITE, INDEFINITE)),
        0x7F80_0001.. => Some((Real(bits | QUIET), Real(bits | QUIET))),
        _ => None,
    };
    assert_eq!(Real(bits).plain_angle(), expected);
}

/// 全ての数: 2^31 より小さい大きさなら、差が 1/2 までの整数で、ちょうど真ん中なら偶数。他と NaN は -2^31。
#[kani::proof]
#[kani::unwind(1)]
fn real_nearest() {
    let value = Real(kani::any());
    let whole = value.nearest();
    let limit = Real::of(2_147_483_648.0);
    if (-limit).at_most(value) && value.below(limit) {
        let past = (Real::from_int(whole) - value).abs();
        assert!(past.at_most(Real::HALF) && (!past.equals(Real::HALF) || whole % 2 == 0));
    } else {
        assert!(whole == i32::MIN);
    }
}
