//! 数字の置き換えの移し方の試験。

use proptest::prelude::*;

use super::{Setting, Words, applied};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 置き換え方ごとに、数字の言語・fContextDigits・fDigitSubstitute を、ビットを一つずつ数えて組んだ値と同じにする。
    #[test]
    fn the_setting_is_moved_bit_by_bit(languages: u32, code in prop_oneof![0u32..5, any::<u32>()], control: u32, state: u16) {
        let found = applied(Setting { languages, code }, Words { control, state });
        let kind = code % 256;
        if kind > 3 {
            prop_assert_eq!(found, None);
        } else {
            let language = if kind == 0 || kind == 3 { languages / 0x1_0000 } else { languages % 0x1_0000 };
            let high = (17..32).filter(|bit| control >> bit & 1 == 1).fold(0u32, |sum, bit| sum.strict_add(1u32.strict_shl(bit)));
            let word = high.strict_add(if kind == 0 { 0x1_0000 } else { 0 }).strict_add(language);
            let others = state & 0xFEFF;
            let half = others.strict_add(if kind == 1 { 0 } else { 0x100 });
            prop_assert_eq!(found, Some(Words { control: word, state: half }));
        }
    }
}
