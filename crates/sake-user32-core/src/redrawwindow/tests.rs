//! RedrawWindow の旗の読みと、隠れたウィンドウの性質。

use proptest::prelude::*;
use sake_winapi::guest::Va;
use sake_winapi::args::{Flags, Hrgn, Hwnd};
use sake_winapi::step::{Operation, Step};
use sake_winapi::word::TRUE;

use super::{Reach, Redraw, RedrawWindow, Redrawing, read};
use crate::invalidate::{Screens, View};
use crate::paints::Paints;
use crate::testing::{Styled, guest_of, no_strays, thread_of, windows_styled};
use crate::updatewindow::GuestClasses;
use crate::window::Family;

const WINDOW: Hwnd = Hwnd(2);

struct Nothing;

impl Screens for Nothing {
    fn is_screen(&self, _: Hwnd) -> bool {
        false
    }
}

impl GuestClasses for Nothing {
    fn guest_class(&self, _: Hwnd) -> bool {
        true
    }
}

proptest! {
    /// 旗の一つずつの意味は RDW_INVALIDATE 1・ERASE 4・NOCHILDREN 0x40・ALLCHILDREN 0x80・UPDATENOW 0x100・FRAME 0x400。
    #[test]
    fn every_flag_word_is_read_or_refused(bits in any::<[bool; 6]>(), other in prop_oneof![Just(0u32), Just(2u32), Just(8), Just(0x20), Just(0x200), Just(0x800)]) {
        let [invalidate, erase, alone, all, now, frame] = bits;
        let pick = |set: bool, value: u32| if set { value } else { 0 };
        let flags = pick(invalidate, 1) | pick(erase, 4) | pick(alone, 0x40) | pick(all, 0x80) | pick(now, 0x100) | pick(frame, 0x400) | other;
        let wanted = match (other, invalidate, alone, all) {
            (0, true, true, true) => None,
            (0, true, _, _) => {
                let reach = if alone { Reach::Alone } else if all { Reach::All } else { Reach::Overdrawn };
                Some(Redraw::Invalidate { reach, erase, frame, now })
            }
            (0, false, false, _) if now && !erase && !frame => Some(Redraw::Now),
            _ => None,
        };
        prop_assert_eq!(read(flags), wanted);
    }

    #[test]
    fn a_hidden_window_is_not_changed(flags in prop_oneof![Just(0x1u32), Just(0x5), Just(0x105), Just(0x485), Just(0x585)]) {
        let window = Styled { thread: 1, family: Family::Top, children: Vec::new(), style: 0, ex_style: 0, visible: false };
        let windows = windows_styled([(WINDOW, window)]);
        let (mut paints, mut memory) = (Paints::default(), sake_ordered::BTreeMap::new());
        paints.open(WINDOW);
        let view = View { windows: &windows, paints: &mut paints, strays: no_strays(), screens: &Nothing, thread: thread_of(1), guest: guest_of(&mut memory) };
        let answered = RedrawWindow::start(Redrawing { view, classes: &Nothing }, (WINDOW, Va::new(0), Hrgn(0), Flags(flags)));
        prop_assert!(matches!(answered, Ok(Step::Done(answer)) if answer.value == TRUE));
        prop_assert!(paints.get(WINDOW).is_some_and(|paint| paint.update.bounds().is_none()));
    }
}
