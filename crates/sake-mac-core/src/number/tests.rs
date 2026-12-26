use proptest::prelude::*;

use super::{INVALID, RANGE, read};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 書いた数は、どの基数でも読み戻せる。`end` は書いた数の終わり。
    #[test]
    fn numbers_read_back(value in any::<i64>(), base in 2..=36_u32, spaces in "[ \t\n\r]{0,3}", tail in "[ ,;!]{0,3}") {
        let mut digits = Vec::new();
        let mut left = value.unsigned_abs();
        loop {
            let digit = u32::try_from(left.checked_rem(u64::from(base)).unwrap()).unwrap();
            digits.push(std::char::from_digit(digit, base).unwrap());
            left = left.checked_div(u64::from(base)).unwrap();
            if left == 0 {
                break;
            }
        }
        let sign = if value < 0 { "-" } else { "" };
        let written: String = sign.chars().chain(digits.into_iter().rev()).collect();
        let text = format!("{spaces}{written}{tail}");
        let number = read(text.as_bytes(), i32::try_from(base).unwrap());
        prop_assert_eq!(number.signed().bits, value.cast_unsigned());
        prop_assert_eq!(number.signed().errno, None);
        prop_assert_eq!(number.end, spaces.len().saturating_add(written.len()));
        prop_assert_eq!(number.unsigned().bits, value.cast_unsigned());
    }

    /// 超える数は端の値と `ERANGE`、読めない形は 0 と `EINVAL` で `end` は 0。
    #[test]
    fn numbers_out_of_range_and_missing(extra in 1..1000_u128, junk in "[^0-9+\\- \t\n\r\x0b\x0c]{0,4}", base in prop_oneof![Just(1), Just(37), Just(-1), Just(10)]) {
        let past = format!("{}", u128::from(u64::MAX).saturating_add(extra));
        let number = read(past.as_bytes(), 10);
        prop_assert_eq!((number.unsigned().bits, number.unsigned().errno), (u64::MAX, Some(RANGE)));
        prop_assert_eq!((number.signed().bits, number.signed().errno), (u64::MAX >> 1, Some(RANGE)));
        prop_assert_eq!(number.end, past.len());
        let number = read(junk.as_bytes(), base);
        prop_assert_eq!((number.signed().bits, number.signed().errno, number.end), (0, Some(INVALID), 0));
    }
}
