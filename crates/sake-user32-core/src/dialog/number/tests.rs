//! 数の読み書きの性質の試験。

use proptest::prelude::*;

use super::{number, spelled};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// SetDlgItemInt が書く文字を GetDlgItemInt が読むと、元の値になる。-2147483648 だけは "-0" になる。
    #[test]
    fn a_written_number_reads_back(value in prop_oneof![any::<u32>(), Just(0x8000_0000), Just(0), Just(u32::MAX)], signed: bool, spaces in 0_usize..3) {
        let (negative, digits) = spelled(value, signed);
        let mut text = vec![b' '; spaces];
        if negative {
            text.push(b'-');
        }
        text.extend_from_slice(digits.to_string().as_bytes());
        let expected = if signed && value == 0x8000_0000 { (0, true) } else { (value, true) };
        prop_assert_eq!(number(&text, signed), expected);
    }

    /// 数の後の字は、そこまでの値を変えずに、読み切れた印だけを下ろす。
    #[test]
    fn a_trailing_letter_clears_the_whole_mark(value in 0_u32..1_000_000, letter in b'a'..=b'z') {
        let mut text = value.to_string().into_bytes();
        text.push(letter);
        prop_assert_eq!(number(&text, false), (value, false));
    }
}
