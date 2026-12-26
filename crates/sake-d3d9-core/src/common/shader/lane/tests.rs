use super::{fraction, lit_power, log_two, partial, power_of_two, reciprocal, reciprocal_root, split};
use proptest::prelude::*;

/// 実機 (guest/d3d8vs.golden) の端の値の答え。
#[test]
fn special_values_match_windows() {
    let bits = |value: f32| value.to_bits();
    assert_eq!(bits(reciprocal(-0.0)), 0x7F7F_FFFF);
    assert_eq!(bits(reciprocal_root(0.0)), 0x7F7F_FFFF);
    assert_eq!(bits(log_two(0.0)), 0xFF7F_FFFF);
    assert_eq!(bits(power_of_two(-129.0)), 0x0010_0000);
    assert_eq!(bits(log_two(f32::from_bits(0x3F7F_FFFF))), 0xB3B8_AA3B);
    assert_eq!(bits(reciprocal_root(f32::from_bits(0x3EAA_AAAB))), 0x3FDD_B3D8);
    assert_eq!(bits(partial(power_of_two(-2.5))), 0x3E35_0400);
    assert_eq!(split(0.0), (f32::MIN, 1.0));
    assert_eq!(split(f32::from_bits(1)), (-127.0, f32::from_bits(0x3F80_0001)));
    assert_eq!(bits(lit_power(f32::from_bits(0x3F80_0347), 200.0)), 0x3F81_A62A);
    assert_eq!(bits(lit_power(f32::from_bits(0x3F7F_FCB9), -200.0)), 0x3F80_D26C);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 正規の数の logp は、指数部と仮数を掛け合わせると元の大きさになる。
    #[test]
    fn split_rebuilds_the_magnitude(bits in 0x0080_0000_u32..0x7F80_0000) {
        let value = f32::from_bits(bits);
        let (exponent, mantissa) = split(value);
        prop_assert_eq!(f64::from(mantissa) * libm::pow(2.0, f64::from(exponent)), f64::from(value));
    }

    /// 小数の部分は、整数の部分を引いた残りで、0 以上 1 以下。
    #[test]
    fn fraction_is_what_floor_leaves(value in -1.0e6_f32..1.0e6) {
        let got = fraction(value);
        prop_assert!((0.0..=1.0).contains(&got));
        prop_assert_eq!(got, value - libm::floorf(value));
    }
}
