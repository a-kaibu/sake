//! UpdateWindow の性質。

use proptest::prelude::*;
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Operation, Step};

use super::{Flush, GuestClasses, UpdateWindow, Updating};
use crate::paints::Paints;
use crate::testing::{Styled, thread_of, windows_styled};
use crate::window::Family;

const WINDOW: Hwnd = Hwnd(0x1_0010);

struct NoGuests;

impl GuestClasses for NoGuests {
    fn guest_class(&self, _: Hwnd) -> bool {
        false
    }
}

proptest! {
    #[test]
    fn only_a_window_with_an_update_is_painted(visible in any::<bool>(), pending in any::<bool>()) {
        let window = Styled { thread: 1, family: Family::Top, children: Vec::new(), style: 0, ex_style: 0, visible };
        let windows = windows_styled([(WINDOW, window)]);
        let mut paints = Paints::default();
        paints.open(WINDOW);
        if pending {
            paints.get_mut(WINDOW).unwrap().renew(windows.get(&WINDOW).unwrap().client());
        }
        let view = Updating { windows: &windows, paints: &mut paints, classes: &NoGuests, thread: thread_of(1) };
        let step = UpdateWindow::start(view, (WINDOW,));
        let sent = matches!(step, Ok(Step::Ask(Flush::One(hwnd), ())) if hwnd == WINDOW);
        prop_assert_eq!(sent, visible && pending);
        let quiet = matches!(step, Ok(Step::Done(answer)) if answer.value == 1);
        prop_assert_eq!(quiet, !(visible && pending));
    }
}
