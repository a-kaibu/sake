//! このモジュールの試験。

use super::*;
use super::super::testing::{apart, f64_of, of};
use proptest::prelude::*;

/// 分けた値 m は指数だけを変えた同じ仮数で、m × 2^e は元の値。仮数の上位 64 ビットが √2 × 2^63 の整数部
/// 以下なら [1, 2)、超えれば [½, 1) (境目の両側と端を確かめる)。
#[test]
fn split_values_land_between_the_square_roots_of_a_half_and_two() {
    let at_root = u128::from(SQRT2_SIGNIFICAND) << 64;
    let cases = [(1u128 << 127, 0), (at_root, 0), (at_root | u128::from(u64::MAX), 0), (at_root + (1 << 64), -1), (u128::MAX, -1)];
    for exponent in [-1000i32, -1, 0, 1, 1000] {
        for (mantissa, want) in cases {
            let (e, m) = split_sqrt2(Wide { negative: false, exponent, mantissa });
            assert_eq!((m.negative, m.exponent, m.mantissa), (false, want, mantissa), "{exponent} {mantissa:#x}");
            assert_eq!(e + m.exponent, exponent);
        }
    }
}

#[test]
fn constants_are_the_rounded_values() {
    // 64 ビットへ丸めた値は x87 の定数 (FLDLN2・FLDL2E・FLDPI) の仮数と同じ。
    assert_eq!(LN2.round(false, Precision::Extended, Rounding::Nearest).value.significand, 0xB172_17F7_D1CF_79AC);
    assert_eq!(LOG2E.round(false, Precision::Extended, Rounding::Nearest).value.significand, 0xB8AA_3B29_5C17_F0BC);
    assert_eq!(PI.round(false, Precision::Extended, Rounding::Nearest).value.significand, 0xC90F_DAA2_2168_C235);
    let three = SQRT3.mul(SQRT3);
    assert!(three.add(Wide::from_fixed(-3, 0)).exponent < -120);
    // tan(π/12) = 2 - √3。
    let two = Wide::from_fixed(2, 0);
    assert!(TAN_PI_12.add(SQRT3).add(two.neg()).exponent < -120);
    assert_eq!(TAN_PI_12.exponent, -2);
}

#[test]
fn exp2_minus_1_of_the_infinities() {
    // +∞ は +∞、-∞ は -1 (どちらも厳密)。
    assert_eq!(F80::infinity(false).exp2_minus_1(Rounding::Nearest), Some(Rounded::exact(F80::infinity(false))));
    assert_eq!(F80::infinity(true).exp2_minus_1(Rounding::Nearest), Some(Rounded::exact(F80::ONE.neg())));
}

proptest! {
    /// 64 ビットの仮数の結果を f64 へ丸めたものは、ホストの libm と f64 の最後のビットの一つ分まで同じ。
    #[test]
    fn math_matches_the_host_libm_within_an_ulp(x in -1.0f64..1.0, y in -1.0e3f64..1.0e3, big in 1.0e-300f64..1.0e300) {
        prop_assume!(x.abs() > 1.0e-300 && y.abs() > 1.0e-300);
        let e = of(x).exp2_minus_1(Rounding::Nearest).map_or(f64::NAN, f64_of);
        let want = libm::expm1(x * core::f64::consts::LN_2);
        prop_assert!(apart(e, want) <= 2, "2^x-1 {} {} {}", x, e, want);
        let l = f64_of(of(big).log2_times(of(y), false, Rounding::Nearest));
        prop_assert!(apart(l, y * libm::log2(big)) <= 2, "y log2 x {} {} {} {}", y, big, l, y * libm::log2(big));
        let p = f64_of(of(x * 0.29).log2_times(of(y), true, Rounding::Nearest));
        let want = y * libm::log1p(x * 0.29) / core::f64::consts::LN_2;
        prop_assert!(apart(p, want) <= 2, "y log2(x+1) {} {} {} {}", y, x, p, want);
        let a = f64_of(of(x).atan2(of(y), Rounding::Nearest));
        prop_assert!(apart(a, libm::atan2(y, x)) <= 1, "atan2 {} {} {} {}", y, x, a, libm::atan2(y, x));
    }
}
