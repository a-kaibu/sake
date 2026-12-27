//! DECIMAL の順と、値の順の性質試験。

use proptest::prelude::*;

use crate::decimal::Decimal;

/// 値 `value` を桁 `scale` で割った DECIMAL。
fn decimal(value: i64, scale: u32) -> Decimal {
    Decimal { negative: value < 0, scale, value: u128::from(value.unsigned_abs()) }
}

proptest! {
    /// 左右を入れ替えた順の答えを戻すと、元の順の答え。二回入れ替えれば変わらない。
    #[test]
    fn reversed_answers_swap_the_sides(left: i8, right: i8, failure: u32) {
        prop_assert_eq!(super::reversed(super::code(left.cmp(&right))), super::code(right.cmp(&left)));
        prop_assert_eq!(super::reversed(super::reversed(failure)), failure);
    }

    /// 9 桁までの桁の DECIMAL の順は、分母を払った整数の順と同じ。
    #[test]
    fn decimals_order_like_their_values(left: i64, right: i64, scales in (0u32..=9, 0u32..=9)) {
        let whole = |value: i64, other: u32| i128::from(value).saturating_mul(10_i128.saturating_pow(other));
        let expected = whole(left, scales.1).cmp(&whole(right, scales.0));
        prop_assert_eq!(decimal(left, scales.0).order(&decimal(right, scales.1)), expected);
    }

    /// 桁を足して同じ値にした DECIMAL は等しい。
    #[test]
    fn trailing_zeros_do_not_matter(value: u32, scale in 0u32..=9, more in 0u32..=9) {
        let one = decimal(i64::from(value), scale);
        let other = Decimal { negative: false, scale: scale.saturating_add(more), value: u128::from(value).saturating_mul(10_u128.saturating_pow(more)) };
        prop_assert_eq!(one.order(&other), core::cmp::Ordering::Equal);
    }
}
