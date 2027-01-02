//! 送る引数の性質。

use proptest::prelude::*;
use crate::testing::any_rect as rect;
use sake_winapi::args::Hwnd;

use super::{CALC_POS, CalcSize, WindowPos, inactive_wparam, position};

proptest! {
    #[test]
    fn inactive_carries_the_minimized_mark(minimized in any::<bool>()) {
        prop_assert_eq!(inactive_wparam(minimized) != 0, minimized);
        prop_assert_eq!(inactive_wparam(minimized) & 0xFFFF, 0);
    }

    #[test]
    fn a_position_is_the_corner_and_the_size(rect in rect()) {
        let [x, y, width, height] = position(rect);
        prop_assert_eq!([x, y], [rect.left, rect.top]);
        prop_assert_eq!([width, height], [rect.right.saturating_sub(rect.left), rect.bottom.saturating_sub(rect.top)]);
    }

    #[test]
    fn a_window_position_is_seven_words(hwnd in any::<u32>(), after in any::<u32>(), words in any::<[i32; 4]>(), flags in any::<u32>()) {
        let bytes = WindowPos { hwnd: Hwnd(hwnd), after, rect: words, flags }.bytes();
        prop_assert_eq!(bytes.len(), 28);
        prop_assert_eq!(&bytes[0..4], &hwnd.to_le_bytes());
        prop_assert_eq!(&bytes[24..28], &flags.to_le_bytes());
    }

    #[test]
    fn the_calculation_block_holds_the_rects_and_the_position(proposed in rect(), window in rect(), client in rect()) {
        let pos = WindowPos { hwnd: Hwnd(1), after: 2, rect: position(proposed), flags: 3 };
        let bytes = CalcSize { proposed, window, client }.bytes(pos);
        prop_assert_eq!(bytes.len(), CALC_POS + 4 + 28);
        prop_assert_eq!(&bytes[0..16], &proposed.bytes()[..]);
        prop_assert_eq!(&bytes[CALC_POS + 4..], &pos.bytes()[..]);
    }
}
