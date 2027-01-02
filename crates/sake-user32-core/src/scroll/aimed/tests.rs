//! 範囲を置く相手の判断の性質。

use crate::scroll::How;
use proptest::prelude::*;
use sake_winapi::args::Hwnd;

use super::{LastError, Seen, Settled, for_child, for_handle, other_window};
use crate::scroll::{Scroll, WS_HSCROLL, WS_VSCROLL};
use crate::testing::{Styled, windows_styled};
use crate::window::Family;
use crate::windows::Windows;

const WINDOW: Hwnd = Hwnd(0x1_0020);
const CAPTIONED_CHILD: u32 = 0x40CC_0000;

fn one(style: u32, family: Family) -> Windows {
    windows_styled([(WINDOW, Styled { thread: 1, family, children: Vec::new(), style, ex_style: 0, visible: style & 0x1000_0000 != 0 })])
}

fn settled() -> Settled {
    Settled { scroll: Scroll::default(), style: 0, error: None, draws: 3 }
}

proptest! {
    #[test]
    fn a_top_window_without_a_caption_is_another_window(style in any::<u32>(), open in any::<bool>()) {
        let style = style & !0x40C0_0000;
        let windows = one(style, Family::Top);
        let other = windows.get(&WINDOW).map(|window| other_window(&windows, window, Seen::Child, open));
        prop_assert_eq!(other, Some(true));
    }

    #[test]
    fn a_child_is_never_redrawn_and_others_are_unchanged(style in prop_oneof![Just(CAPTIONED_CHILD), any::<u32>()], barred in any::<bool>(), bars in any::<bool>(), info in any::<bool>()) {
        let how = if info { How::Child } else { How::Range };
        let mut given = settled();
        given.style = if bars { WS_VSCROLL } else { 0 };
        let windows = one(style, Family::Top);
        let after = for_handle(&windows, WINDOW, given, barred, how);
        prop_assert_eq!(Some(after), windows.get(&WINDOW).map(|window| for_child(window, given, barred, how)));
        if style & 0x4000_0000 == 0 {
            prop_assert_eq!(after, given);
        } else {
            prop_assert_eq!(after.draws, 0);
            if style == CAPTIONED_CHILD {
                prop_assert_eq!(after.error, Some(LastError::Success));
            } else if barred && given.style & (WS_VSCROLL | WS_HSCROLL) == 0 {
                prop_assert_eq!(after.error, Some(if info { LastError::Success } else { LastError::NoScrollBars }));
            }
        }
    }
}
