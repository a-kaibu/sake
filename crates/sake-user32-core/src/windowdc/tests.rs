//! GetWindowDC の性質。

use proptest::prelude::*;
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Operation, Step};

use super::{Frame, Framed, Framing, GetWindowDc, KeptDcs, screen_window};
use crate::styles::WS_CLIPCHILDREN;
use crate::testing::{Styled, thread_of, windows_styled};
use crate::window::{DESKTOP, Family};

const WINDOW: Hwnd = Hwnd(0x1_0010);

struct Kept(bool);

impl KeptDcs for Kept {
    fn keeps_dc(&self, _: Hwnd) -> bool {
        self.0
    }
}

proptest! {
    #[test]
    fn only_null_and_the_desktop_are_the_screen(hwnd in prop_oneof![Just(0u32), Just(DESKTOP), any::<u32>()]) {
        prop_assert_eq!(screen_window(hwnd), hwnd == 0 || hwnd == DESKTOP);
    }

    #[test]
    fn only_a_plain_window_gets_a_frame_dc(clips in any::<bool>(), kept in any::<bool>(), owner in 1u32..3, dc in any::<u32>()) {
        let style = if clips { WS_CLIPCHILDREN } else { 0 };
        let window = Styled { thread: owner, family: Family::Top, children: Vec::new(), style, ex_style: 0, visible: true };
        let windows = windows_styled([(WINDOW, window)]);
        let kept_dcs = Kept(kept);
        let view = || Framing { windows: &windows, kept: &kept_dcs, thread: thread_of(1) };
        let mut step = GetWindowDc::start(view(), (WINDOW,));
        if owner != 1 {
            let asked = matches!(step, Ok(Step::Ask(Frame::SameProcess { owner }, _)) if owner == thread_of(2));
            prop_assert!(asked);
            let Ok(Step::Ask(_, next)) = step else { return Ok(()) };
            step = GetWindowDc::resume(view(), next, Framed::Checked);
        }
        if clips || kept {
            prop_assert!(step.is_err());
            return Ok(());
        }
        let Ok(Step::Ask(Frame::Whole { hwnd, .. }, next)) = step else { return Err(TestCaseError::fail("枠の頼みが無い")) };
        prop_assert_eq!(hwnd, WINDOW);
        let made = matches!(GetWindowDc::resume(view(), next, Framed::Dc(dc)), Ok(Step::Done(answer)) if answer.value == dc);
        prop_assert!(made);
    }
}
