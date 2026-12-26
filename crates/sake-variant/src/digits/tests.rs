//! 十進の数字の列の性質。Windows 実機との照合は guest/vardec.c などの縦断試験。

use proptest::prelude::*;

use super::{Digits, Keep, length};
use crate::Refused;

/// 数字を並べた整数。
fn number(digits: &[u8]) -> u128 {
    digits.iter().fold(0, |all: u128, digit| all.saturating_mul(10).saturating_add(u128::from(*digit)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// 丸めた整数は、整数の割り算の商と余りから決めたもの (真ん中なら偶数)。数字の前後の 0 は値を変えない。
    #[test]
    fn rounding_is_the_nearest_even(digits in prop::collection::vec(0..10u8, 1..16), power in 0..9u32, down in prop::option::of((0..3u128, 0..3u128)), negative in any::<bool>(), zeros in 0..3usize) {
        let value = number(&digits);
        let made = Digits::new(negative, &[vec![0; zeros], digits.clone(), vec![0; zeros]].concat(), 0_i32.saturating_sub_unsigned(power).saturating_sub(length(&vec![0; zeros])));
        let by = 10_u128.pow(power);
        let (whole, rest) = (value.div_euclid(by), value.rem_euclid(by));
        let up = match rest.saturating_mul(2).cmp(&by) {
            core::cmp::Ordering::Less => false,
            core::cmp::Ordering::Equal => whole.rem_euclid(2) == 1,
            core::cmp::Ordering::Greater => true,
        };
        let nearest = whole.saturating_add(u128::from(up));
        let keep = Keep { places: 0, most: 20 };
        prop_assert_eq!(made.rounded(keep), Ok(nearest));
        prop_assert_eq!(made.negative(), negative);
        // 範囲に在る値だけは切り捨てる。
        let down = down.map(|(before, after)| (whole.saturating_sub(before), whole.saturating_sub(before).saturating_add(after)));
        let ranges = down.as_slice();
        let inside = ranges.iter().any(|(first, last)| (*first..=*last).contains(&whole));
        prop_assert_eq!(made.kept(keep, ranges), Ok(if inside { whole } else { nearest }));
        // 小数点の下の桁を残すと、残した桁の分だけ大きい整数になる。
        prop_assert_eq!(made.rounded(Keep { places: power.cast_signed(), most: 20 }), Ok(value));
        // 整数の部分の桁の数が限りを超えれば断る。
        if whole > 0 {
            let count = i32::try_from(whole.to_string().len()).unwrap();
            prop_assert_eq!(made.rounded(Keep { places: 0, most: count }), Ok(nearest));
            prop_assert_eq!(made.rounded(Keep { places: 0, most: count.saturating_sub(1) }), Err(Refused::Overflow));
        }
    }

    /// 実数は、始めの 19 桁 (単精度は 12 桁) の綴りを読んだ値。16777217 は隣り合う単精度の数の真ん中で、後ろの桁を見るかどうかで答えが変わる。
    #[test]
    fn reals_read_the_first_digits(digits in prop_oneof![prop::collection::vec(1..10u8, 1..25), prop::sample::select(vec![0..3usize, 3..5, 9..13]).prop_flat_map(|zeros| (zeros, 1..10u8)).prop_map(|(zeros, last)| [vec![1, 6, 7, 7, 7, 2, 1, 7], vec![0; zeros], vec![last]].concat())], exponent in -60..60i32, negative in any::<bool>()) {
        let made = Digits::new(negative, &digits, exponent);
        let text = |most: usize| {
            let kept = digits.len().min(most);
            let sign = if negative { "-" } else { "" };
            format!("{sign}{}e{}", number(&digits[..kept]), exponent.saturating_add(length(&digits[kept..])))
        };
        prop_assert_eq!(made.double().map(f64::to_bits), Ok(text(19).parse::<f64>().unwrap().to_bits()));
        let single = text(12).parse::<f32>().unwrap();
        prop_assert_eq!(made.single().map(f32::to_bits), if single.is_finite() { Ok(single.to_bits()) } else { Err(Refused::Overflow) });
    }
}
