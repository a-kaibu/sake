//! DrawTextEx の計算の性質。

use proptest::prelude::*;

use super::{Flags, Margins, flags, params, tab_step};
use crate::drawtext::TabStep;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// cbSize が 20 のときだけ欄を読み、余白は左右の和になる。
    #[test]
    fn the_fields_are_read_back(size in prop_oneof![Just(20u32), any::<u32>()], tab in any::<i32>(), left in any::<i32>(), right in any::<i32>(), drawn in any::<u32>()) {
        let words = [size, tab.cast_unsigned(), left.cast_unsigned(), right.cast_unsigned(), drawn];
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let bytes: [u8; 20] = bytes.try_into().map_err(|_| TestCaseError::fail("大きさ"))?;
        let read = params(bytes);
        prop_assert_eq!(read.map(|read| (read.tab, read.margins)), (size == 20).then(|| (tab, left.checked_add(right).map(Margins))));
    }

    /// 旗は大きさを測る二つを持つときだけ読み、他の三つは意味になる。
    #[test]
    fn only_the_measuring_flags_are_read(asked in any::<u32>()) {
        let read = flags(0x440 | (asked & 0x990));
        let expected = Flags { marks: asked & 0x800 == 0, wraps: asked & 0x10 != 0, tab_stops: asked & 0x80 != 0 };
        prop_assert_eq!(read, Some(expected));
        prop_assert_eq!(flags(asked).is_some(), asked & !0x990 == 0x440);
    }

    /// タブの間隔は指定の文字数分で、無いか 0 なら 8 文字分。
    #[test]
    fn the_tab_step_follows_the_length(average in 1i32..1000, chars in 1i32..1000) {
        prop_assert_eq!(tab_step(average, Some(chars)), Some(TabStep::pixels(average.saturating_mul(chars))));
        prop_assert_eq!(tab_step(average, Some(0)), tab_step(average, None));
        prop_assert_eq!(tab_step(average, None), TabStep::of(average));
        prop_assert_eq!(tab_step(average, chars.checked_neg()), None);
    }

    /// 余白を引いた幅に足し戻すと元の幅になる。
    #[test]
    fn margins_are_taken_from_the_room_and_added_to_the_width(width in any::<i32>(), margins in any::<i32>()) {
        let margins = Margins(margins);
        if let Some(room) = margins.room(width) {
            prop_assert_eq!(margins.widened(room), Some(width));
        }
    }
}
