use proptest::prelude::*;

use super::stacked_bytes;

proptest! {
    /// 引数の語の数の分だけ、4 バイトずつ。
    #[test]
    fn each_word_is_four_bytes(words in any::<u8>()) {
        let bytes = stacked_bytes(words);
        prop_assert_eq!(bytes.checked_div(4), Some(usize::from(words)));
        prop_assert_eq!(bytes.checked_rem(4), Some(0));
    }
}
