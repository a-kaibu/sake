//! WindowFromDC の性質。

use proptest::prelude::*;
use sake_winapi::args::{Hdc, Hwnd};
use sake_winapi::step::{Operation, Step};

use super::{DcAim, WindowFromDc};
use crate::window::DESKTOP;

proptest! {
    #[test]
    fn the_aim_decides_the_answer(dc in any::<u32>(), kind in 0u8..4, hwnd in any::<u32>()) {
        let (aim, expected) = match kind {
            0 => (DcAim::Window(Hwnd(hwnd)), Some(hwnd)),
            1 => (DcAim::Nothing, Some(0)),
            2 => (DcAim::Screen, Some(DESKTOP)),
            _ => (DcAim::Other, None),
        };
        let asked = WindowFromDc::start((), (Hdc(dc),));
        prop_assert!(matches!(asked, Ok(Step::Ask(lookup, ())) if lookup.dc.0 == dc));
        let answered = match WindowFromDc::resume((), (), aim) {
            Ok(Step::Done(answer)) => Some(answer.value),
            _ => None,
        };
        prop_assert_eq!(answered, expected);
    }
}
