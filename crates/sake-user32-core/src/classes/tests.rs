//! クラスの値の型の性質。

use proptest::prelude::*;

use super::ClassExtra;

proptest! {
    /// 追加のバイトは、収まる位置の 4 バイトと 2 バイトだけを読み書きする。
    #[test]
    fn extra_bytes_keep_what_was_written(length in 0_u32..32, offset in 0_u32..40, value: [u8; 4], word: u16) {
        let mut extra = ClassExtra::zeroed(length);
        prop_assert!(extra.length() == length);
        extra.set_long(offset, value);
        let fits = offset.checked_add(4).is_some_and(|end| end <= length);
        prop_assert!(extra.long(offset) == fits.then_some(value));
        let fits_word = offset.checked_add(2).is_some_and(|end| end <= length);
        let before = extra.word(offset, Some(word));
        prop_assert!(before.is_some() == fits_word);
        prop_assert!(extra.word(offset, None) == fits_word.then_some(u32::from(word)));
    }
}
