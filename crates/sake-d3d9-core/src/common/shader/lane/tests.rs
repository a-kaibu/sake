use super::{fraction, less, lit_power, log_two, mul, not_less, partial, power_of_two, reciprocal, reciprocal_root, split};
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

    /// 掛け算は非数でなければ単精度の積で、非数は左の入力の非数、次に右の入力の非数、どちらも無ければ既定の非数。
    #[test]
    fn a_product_passes_the_first_nan(left in any::<u32>(), right in any::<u32>()) {
        let (a, b) = (f32::from_bits(left), f32::from_bits(right));
        let expected = match ((a * b).is_nan(), a.is_nan(), b.is_nan()) {
            (false, _, _) => (a * b).to_bits(),
            (true, true, _) => left | 0x0040_0000,
            (true, false, true) => right | 0x0040_0000,
            (true, false, false) => 0xFFC0_0000,
        };
        prop_assert_eq!(mul(a, b).to_bits(), expected);
    }

    /// 比べる命令の答えは 0 か 1 で、非数が無ければ片方だけが 1。非数があればどちらも 0。
    #[test]
    fn comparisons_split_the_ordered_pairs(left in any::<u32>(), right in any::<u32>()) {
        let (a, b) = (f32::from_bits(left), f32::from_bits(right));
        let ordered = !a.is_nan() && !b.is_nan();
        prop_assert_eq!(less(a, b) + not_less(a, b), if ordered { 1.0 } else { 0.0 });
        prop_assert_eq!(less(a, b) == 1.0, a < b);
    }

    /// 逆数は符号を保ち、掛けて戻すと 1 に近い。
    #[test]
    fn a_reciprocal_multiplies_back(value in prop_oneof![-1.0e30_f32..-1.0e-30, 1.0e-30_f32..1.0e30]) {
        let got = reciprocal(value);
        prop_assert_eq!(got.is_sign_negative(), value.is_sign_negative());
        prop_assert!((f64::from(got) * f64::from(value) - 1.0).abs() <= f64::from(f32::EPSILON));
    }

    /// 平方根の逆数は大きさだけで決まり、二乗して掛けると 1 に近い。
    #[test]
    fn a_reciprocal_root_reads_the_magnitude(value in 1.0e-30_f32..1.0e30) {
        let got = reciprocal_root(value);
        prop_assert_eq!(got.to_bits(), reciprocal_root(-value).to_bits());
        prop_assert!((f64::from(got) * f64::from(got) * f64::from(value) - 1.0).abs() <= 4.0 * f64::from(f32::EPSILON));
    }

    /// 対数は大きさだけで決まり、大きさの順を変えず、累乗の逆に近い。
    #[test]
    fn a_logarithm_keeps_the_order(small in 1.0e-30_f32..1.0e30, large in 1.0e-30_f32..1.0e30) {
        let (small, large) = (small.min(large), small.max(large));
        prop_assert!(log_two(small) <= log_two(large));
        prop_assert_eq!(log_two(-small).to_bits(), log_two(small).to_bits());
        let exact = libm::log2(f64::from(small));
        prop_assert!((f64::from(log_two(small)) - exact).abs() <= 2.0 * f64::from(f32::EPSILON) * exact.abs().max(1.0));
    }

    /// 部分の精度の答えは下の 8 桁が 0 で、元の値より大きさが大きくならない。
    #[test]
    fn partial_drops_the_low_bits(bits in any::<u32>()) {
        let value = f32::from_bits(bits);
        let got = partial(value).to_bits();
        prop_assert_eq!(got, if value.is_nan() { bits } else { bits & 0xFFFF_FF00 });
    }
}
