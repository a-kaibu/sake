use super::Bits;
use crate::Broken;
use proptest::prelude::{ProptestConfig, any, prop};
use proptest::{prop_assert, prop_assert_eq, proptest};

/// `0` と `1` の文字の並び (ほかの文字は読みやすさの区切り) のバイト列。最後のバイトは 0 で埋める。
pub(crate) fn pack(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text.chars().filter_map(|digit| digit.to_digit(2)).map(|digit| u8::from(digit == 1)).collect();
    digits.chunks(8).map(|byte| byte.iter().chain(std::iter::repeat(&0)).take(8).fold(0, |all, digit| all << 1 | digit)).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]
    /// どの幅の読み取りの列も、全体を一つの二進数と見た続きの桁を返し、足りない読み取りは位置を動かさない。
    #[test]
    fn reads_are_the_big_endian_number(data in prop::collection::vec(any::<u8>(), 0..24), counts in prop::collection::vec(0_u32..=25, 0..24)) {
        let mut digits = String::new();
        for byte in &data {
            for at in (0..8).rev() {
                digits.push(if byte >> at & 1 == 1 { '1' } else { '0' });
            }
        }
        let mut bits = Bits::new(&data);
        let mut at = 0_usize;
        for count in counts {
            let wide = usize::try_from(count).map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
            let left = digits.len().saturating_sub(at);
            prop_assert_eq!(usize::try_from(bits.left()).ok(), Some(left));
            prop_assert_eq!(bits.whole_bytes_left(), left / 8);
            let expected: String = digits.chars().skip(at).chain(std::iter::repeat('0')).take(wide).collect();
            let expected = u32::from_str_radix(&expected, 2).unwrap_or(0);
            prop_assert_eq!(bits.peek(count), expected);
            if wide <= left {
                let mut single = bits;
                if count == 1 {
                    prop_assert_eq!(single.flag(), Ok(expected == 1));
                }
                prop_assert_eq!(bits.take(count), Ok(expected));
                at = at.saturating_add(wide);
            } else {
                prop_assert_eq!(bits.take(count), Err(Broken::Cut));
                prop_assert_eq!(bits.skip(count), Err(Broken::Cut));
                prop_assert!(usize::try_from(bits.left()).ok() == Some(left));
            }
        }
    }
}
