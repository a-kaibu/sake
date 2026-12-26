//! 16 ビットの API の計算の性質。

use proptest::prelude::*;

use super::{Ratio, mul_div};

#[test]
fn halves_round_away_from_zero_and_zero_divides_overflow() {
    assert_eq!((mul_div(1, Ratio { numerator: 1, denominator: 2 }), mul_div(-1, Ratio { numerator: 1, denominator: 2 }), mul_div(1, Ratio { numerator: 1, denominator: -2 }), mul_div(5, Ratio { numerator: 1, denominator: 3 })), (1, -1, -1, 2));
    assert_eq!((mul_div(1, Ratio { numerator: 1, denominator: 0 }), mul_div(32767, Ratio { numerator: 2, denominator: 1 })), (i16::MIN, i16::MIN));
}

proptest! {
    #[test]
    fn a_product_is_divided_and_rounded(number in any::<i16>(), numerator in any::<i16>(), denominator in any::<i16>()) {
        // 浮動小数点の四捨五入 (0 から遠い方へ) と比べる。16 ビット三つの積と商は倍精度で正確に表せる。
        // 0 を負の数で割った -0 は、0 を足して 0 にする。
        let exact = (f64::from(number) * f64::from(numerator) / f64::from(denominator)).round() + 0.0;
        let want = if denominator != 0 && exact >= f64::from(i16::MIN) && exact <= f64::from(i16::MAX) { exact } else { f64::from(i16::MIN) };
        prop_assert_eq!(f64::from(mul_div(number, Ratio { numerator, denominator })).to_bits(), want.to_bits());
    }
}
