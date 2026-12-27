//! このモジュールの試験。

use super::arithmetic::isqrt;
use super::*;
use proptest::prelude::*;

fn of(value: f64) -> F80 {
    F80::from_f64_bits(value.to_bits()).value
}

#[test]
fn a_third_at_each_precision() {
    let third = |precision| of(1.0).div(of(3.0), precision, Rounding::Nearest);
    let single = third(Precision::Single);
    assert_eq!((single.value.sign_exponent, single.value.significand), (0x3FFD, 0xAAAA_AB00_0000_0000));
    let double = third(Precision::Double);
    assert_eq!((double.value.sign_exponent, double.value.significand), (0x3FFD, 0xAAAA_AAAA_AAAA_A800));
    let extended = third(Precision::Extended);
    assert_eq!((extended.value.sign_exponent, extended.value.significand), (0x3FFD, 0xAAAA_AAAA_AAAA_AAAB));
    // 単精度と拡張精度は切り上げ、倍精度は切り捨て (外へ出る 11 ビットは 0x2AA で半分より小さい)。
    for (rounded, up) in [(single, true), (double, false), (extended, true)] {
        assert_eq!(rounded.raised, Exceptions::PRECISION);
        assert_eq!(rounded.up, up);
    }
}

#[test]
fn invalid_operations_give_the_negative_indefinite() {
    let indefinite = F80 { significand: 0xC000_0000_0000_0000, sign_exponent: 0xFFFF };
    let infinity = F80 { significand: INTEGER, sign_exponent: 0x7FFF };
    assert_eq!(infinity.sub(infinity, Precision::Extended, Rounding::Nearest), Rounded { value: indefinite, raised: Exceptions::INVALID, up: false, wrapped: None });
    assert_eq!(F80::ZERO.div(F80::ZERO, Precision::Extended, Rounding::Nearest).value, indefinite);
    assert_eq!(of(-1.0).sqrt(Precision::Extended, Rounding::Nearest).value, indefinite);
    let by_zero = of(1.0).div(F80::ZERO, Precision::Extended, Rounding::Nearest);
    assert_eq!((by_zero.value, by_zero.raised), (infinity, Exceptions::ZERO_DIVIDE));
}

#[test]
fn exception_bits_and_fields_read_back_what_was_written() {
    let all = [Exceptions::INVALID, Exceptions::DENORMAL, Exceptions::ZERO_DIVIDE, Exceptions::OVERFLOW, Exceptions::UNDERFLOW, Exceptions::PRECISION];
    let mut seen = Exceptions::NONE;
    for (at, one) in all.into_iter().enumerate() {
        assert_eq!(one.bits(), 1 << at);
        assert!(!seen.contains(one));
        seen = seen.with(one);
        assert!(seen.contains(one) && seen.contains(Exceptions::NONE));
    }
    assert_eq!(Exceptions::from_bits(0xFFFF), seen);
    assert_eq!(seen.bits(), 0x3F);
    assert_eq!([0, 1, 2, 3].map(|pc| Precision::from_control(pc << 8)), [Precision::Single, Precision::Extended, Precision::Double, Precision::Extended]);
    assert_eq!([0, 1, 2, 3].map(|rc| Rounding::from_control(rc << 10)), [Rounding::Nearest, Rounding::Down, Rounding::Up, Rounding::Zero]);
    let value = F80 { significand: 0x8123_4567_89AB_CDEF, sign_exponent: 0xC001 };
    let bytes = value.to_bytes();
    assert_eq!(bytes, [0xEF, 0xCD, 0xAB, 0x89, 0x67, 0x45, 0x23, 0x81, 0x01, 0xC0]);
    assert_eq!(F80::from_bytes(bytes), value);
    assert!(value.negative() && !value.abs().negative() && !value.neg().negative() && value.neg().neg() == value);
    assert_eq!((value.exponent(), value.abs().exponent(), value.neg().significand), (0x4001, 0x4001, value.significand));
    let classes = [
        (F80::ZERO, Class::Zero),
        (F80 { significand: 1, sign_exponent: 0 }, Class::Denormal),
        (F80::ONE, Class::Normal),
        (F80 { significand: INTEGER, sign_exponent: 0x7FFF }, Class::Infinity),
        (F80::INDEFINITE, Class::Quiet),
        (F80 { significand: INTEGER | 1, sign_exponent: 0x7FFF }, Class::Signaling),
        (F80 { significand: 1, sign_exponent: 0x3FFF }, Class::Unsupported),
    ];
    for (value, class) in classes {
        assert_eq!(value.class(), class);
        assert_eq!(value.is_nan(), matches!(class, Class::Quiet | Class::Signaling));
    }
}

/// 非正規化数は仮数を左へ寄せ、寄せた分だけ指数を 1 より小さくする (擬似非正規化数は寄せずに指数 1)。
#[test]
fn denormals_unpack_to_a_normalized_significand() {
    for bit in 0..64u32 {
        let value = F80 { significand: 1u64 << bit, sign_exponent: 0 };
        let shift = i32::try_from(63 - bit).unwrap();
        assert_eq!(value.unpack(), (1 - shift, 1u64 << 63), "ビット {bit}");
    }
    assert_eq!(F80 { significand: 0x0000_1234_5678_9ABC, sign_exponent: 0x8000 }.unpack(), (-18, 0x1234_5678_9ABC << 19));
    assert_eq!(F80 { significand: 1 << 63, sign_exponent: 0x4000 }.unpack(), (0x4000, 1 << 63));
}

proptest! {
    #[test]
    fn isqrt_is_the_floor_root(n in any::<u128>()) {
        let root = isqrt(n);
        prop_assert!(root.checked_mul(root).is_some_and(|square| square <= n));
        let next = root + 1;
        prop_assert!(next.checked_mul(next).is_none_or(|square| square > n));
    }

    /// 倍精度の精度で丸めた結果は、正規化数の範囲ではこの CPU の f64 の演算と同じ。
    #[test]
    fn double_precision_matches_the_host(a in any::<f64>(), b in any::<f64>()) {
        prop_assume!(a.is_normal() && b.is_normal());
        for (got, want) in [
            (of(a).add(of(b), Precision::Double, Rounding::Nearest), a + b),
            (of(a).sub(of(b), Precision::Double, Rounding::Nearest), a - b),
            (of(a).mul(of(b), Precision::Double, Rounding::Nearest), a * b),
            (of(a).div(of(b), Precision::Double, Rounding::Nearest), a / b),
            (of(a.abs()).sqrt(Precision::Double, Rounding::Nearest), a.abs().sqrt()),
        ] {
            if want.is_normal() {
                prop_assert_eq!(got.value.to_f64_bits(Rounding::Nearest).0, want.to_bits());
            }
        }
    }

    #[test]
    fn f64_round_trips(bits in any::<u64>()) {
        let value = f64::from_bits(bits);
        prop_assume!(!value.is_nan());
        let (back, raised, _) = F80::from_f64_bits(bits).value.to_f64_bits(Rounding::Nearest);
        prop_assert_eq!(back, bits);
        prop_assert!(!raised.contains(Exceptions::PRECISION));
    }

    #[test]
    fn add_is_commutative(a in any::<u64>(), ea in any::<u16>(), b in any::<u64>(), eb in any::<u16>(), control in any::<u16>()) {
        let (x, y) = (F80 { significand: a, sign_exponent: ea }, F80 { significand: b, sign_exponent: eb });
        let (precision, rounding) = (Precision::from_control(control), Rounding::from_control(control));
        prop_assume!(!x.is_nan() && !y.is_nan());
        prop_assert_eq!(x.add(y, precision, rounding), y.add(x, precision, rounding));
        prop_assert_eq!(x.mul(y, precision, rounding), y.mul(x, precision, rounding));
    }
}
