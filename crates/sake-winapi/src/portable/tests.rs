use proptest::prelude::*;

use sake_mem::guest::Va;

use super::{stacked_bytes, Portable, PointerList, PtrDiff};
use crate::word::Word;

proptest! {
    /// 引数の語の数の分だけ、4 バイトずつ。
    #[test]
    fn each_word_is_four_bytes(words in any::<u8>()) {
        let bytes = stacked_bytes(words);
        prop_assert_eq!(bytes.checked_div(4), Some(usize::from(words)));
        prop_assert_eq!(bytes.checked_rem(4), Some(0));
    }
}

proptest! {
    /// ptrdiff_t は幅ごとに符号を広げて読み、32 ビットに収まらない値は同じ符号の端になる。
    #[test]
    fn a_difference_keeps_its_sign(value in any::<i64>(), narrow in any::<i32>()) {
        let wide = PtrDiff::from_slot(value.cast_unsigned(), Word::Wide).map(|got| got.0);
        prop_assert_eq!(wide, Ok(value));
        let short = PtrDiff::from_slot(u64::from(narrow.cast_unsigned()), Word::Narrow).map(PtrDiff::clamped);
        prop_assert_eq!(short, Ok(narrow));
        let clamped = PtrDiff(value).clamped();
        prop_assert_eq!(i64::from(clamped), value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)));
    }

    /// 番地の欄は、幅の分ずつ先にある。
    #[test]
    fn a_list_steps_by_its_width(at in 0_u32..0x1000_0000, index in 0_u32..64) {
        let wide = PointerList { at: Va::new(at), width: Word::Wide };
        prop_assert_eq!(Some(wide.slot(index).get()), index.checked_mul(8).and_then(|by| at.checked_add(by)));
        let narrow = PointerList { at: Va::new(at), width: Word::Narrow };
        prop_assert_eq!(Some(narrow.slot(index).get()), index.checked_mul(4).and_then(|by| at.checked_add(by)));
    }
}

proptest! {
    #[test]
    fn only_a_wide_negative_index_has_no_offset(value: i32) {
        let offset = |width| crate::portable::ArrayIndex { value, width }.offset();
        prop_assert_eq!(offset(crate::word::Word::Narrow), Some(value.cast_unsigned()));
        prop_assert_eq!(offset(crate::word::Word::Wide), u32::try_from(value).ok());
    }
}
