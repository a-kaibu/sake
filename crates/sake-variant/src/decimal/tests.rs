//! DECIMAL の性質。Windows 実機との照合は guest/vardec.c などの縦断試験。

use core::cmp::Ordering;

use super::{Decimal, PLACES, Precise};
use proptest::prelude::*;

/// 桁の数と、有効な桁が `digits` までの整数の値。
fn short(digits: u32) -> impl Strategy<Value = Decimal> {
    (any::<bool>(), 0..=digits, 0..super::ten(digits)).prop_map(|(negative, scale, value)| Decimal { negative, scale, value })
}

fn any_decimal() -> impl Strategy<Value = Decimal> {
    (any::<bool>(), 0..=PLACES, 0..1_u128 << 96).prop_map(|(negative, scale, value)| Decimal { negative, scale, value })
}

/// 小数点の下を 28 桁まで 0 で埋めた数字の列。長さを揃えて比べると大きさの順になる。
fn digits(of: &Decimal) -> String {
    let scale = usize::try_from(of.scale).expect("桁の数");
    let places = usize::try_from(PLACES).expect("桁の数");
    let width = 40_usize.saturating_add(scale);
    format!("{:0width$}{}", of.value, "0".repeat(places.saturating_sub(scale)))
}

fn reference(left: &Decimal, right: &Decimal) -> Ordering {
    let size = |of: &Decimal| {
        let text = digits(of);
        format!("{text:0>80}")
    };
    let below = |of: &Decimal| of.negative && of.value != 0;
    match (below(left), below(right)) {
        (false, false) => size(left).cmp(&size(right)),
        (true, true) => size(right).cmp(&size(left)),
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// 順は、数字の列で比べた順と同じ。
    #[test]
    fn order_is_by_value(left in any_decimal(), right in any_decimal()) {
        prop_assert_eq!(left.order(&right), reference(&left, &right));
    }

    /// 四語にして読み戻すと同じ値。
    #[test]
    fn words_read_back(value in any_decimal(), kind in any::<u16>()) {
        prop_assert_eq!(Decimal::read(super::Words(value.words(kind))), Some(value));
    }

    /// 有効な桁が 15 までの値は、倍精度の数にして戻しても同じ大きさ。
    #[test]
    fn fifteen_digits_survive_a_double(value in short(15)) {
        let back = Decimal::from_real(value.real(), Precise::Fifteen).expect("96 ビットに入る");
        prop_assert_eq!(back.order(&value), Ordering::Equal, "{:?}", back);
    }

    /// 有効な桁が 7 までの値は、単精度の桁の数でも同じ大きさ。
    #[test]
    fn seven_digits_survive_a_double(value in short(7)) {
        let back = Decimal::from_real(value.real(), Precise::Seven).expect("96 ビットに入る");
        prop_assert_eq!(back.order(&value), Ordering::Equal, "{:?}", back);
    }
}
