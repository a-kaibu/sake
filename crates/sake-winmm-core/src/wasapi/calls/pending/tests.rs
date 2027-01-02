use proptest::prelude::*;
use sake_winapi::word::Word;

use super::string_value;

proptest! {
    /// 型は先頭、番地はプログラムの番地の幅の欄の 8 バイト目、残りは 0。
    #[test]
    fn prop_a_string_value_is_laid_out_by_width(wide: bool, address: u32) {
        let width = if wide { Word::Wide } else { Word::Narrow };
        let mut expected = [0u8; 24];
        expected[0] = 31;
        expected[8..12].copy_from_slice(&address.to_le_bytes());
        let len = if wide { 24 } else { 16 };
        prop_assert_eq!(string_value(width, address), &expected[..len]);
    }
}
