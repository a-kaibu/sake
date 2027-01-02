use proptest::prelude::*;

use super::{Answer, Call, Extended, evaluate};

fn value(call: Call) -> f64 {
    match evaluate(call) {
        Answer::Value(value) | Answer::Exponent { value, .. } | Answer::Parts { fraction: value, .. } => value,
    }
}

/// 倍精度の数と同じ値の拡張倍精度の数。`x` は正規化数。
fn extended(x: f64) -> Extended {
    let bits = x.to_bits();
    let sign = u16::try_from(bits >> 63).unwrap() << 15;
    let field = u16::try_from((bits >> 52) & 0x7FF).unwrap();
    Extended { significand: (bits & 0x000F_FFFF_FFFF_FFFF) << 11 | 1 << 63, top: sign | field.wrapping_add(15_360) }
}

proptest! {
    #[test]
    fn a_number_is_taken_apart_and_put_together(x in proptest::num::f64::NORMAL | proptest::num::f64::SUBNORMAL) {
        let Answer::Exponent { value: mantissa, exponent } = evaluate(Call::Frexp { x }) else { panic!("frexp") };
        prop_assert!((0.5..1.0).contains(&mantissa.abs()));
        prop_assert_eq!(value(Call::Ldexp { x: mantissa, n: i64::from(exponent) }).to_bits(), x.to_bits());
        prop_assert_eq!(value(Call::Logb { x }), f64::from(exponent.wrapping_sub(1)));
        let Answer::Parts { fraction, whole } = evaluate(Call::Modf { x }) else { panic!("modf") };
        prop_assert_eq!(fraction + whole, x);
    }

    #[test]
    fn a_rest_is_smaller_than_the_divisor(x in proptest::num::f64::NORMAL, y in proptest::num::f64::NORMAL) {
        let rest = value(Call::Fmod { x, y });
        prop_assert!(rest.abs() < y.abs() && rest.is_sign_negative() == x.is_sign_negative());
        let near = value(Call::Remainder { x, y });
        prop_assert!(near.abs() <= y.abs() / 2.0);
    }

    #[test]
    fn toward_a_double_is_nextafter(x in proptest::num::f64::NORMAL, y in proptest::num::f64::NORMAL) {
        prop_assert_eq!(value(Call::Nexttoward { x, toward: extended(y) }).to_bits(), value(Call::Nextafter { x, y }).to_bits());
        prop_assert_eq!(value(Call::Nexttoward { x, toward: extended(x) }).to_bits(), x.to_bits());
    }

    #[test]
    fn rounding_clears_the_bits_after_the_point(bits in any::<u64>()) {
        let x = f64::from_bits(bits);
        let exponent = (bits >> 52) & 0x7FF;
        // (指数が 1023 未満なら整数の部分は無く、1075 以上なら端数が無い)
        let cut = match exponent {
            0..1023 => bits & (1 << 63),
            1023..1075 => bits & u64::MAX.wrapping_shl(u32::try_from(1075_u64.wrapping_sub(exponent)).unwrap()),
            _ => bits,
        };
        let cut = if x.is_nan() { bits | 1 << 51 } else { cut };
        prop_assert_eq!(value(Call::Trunc { x }).to_bits(), cut);
        let low = if x < 0.0 && f64::from_bits(cut) != x { (f64::from_bits(cut) - 1.0).to_bits() } else { cut };
        prop_assert_eq!(value(Call::Floor { x }).to_bits(), low);
    }
}
