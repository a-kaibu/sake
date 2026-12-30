use proptest::prelude::*;
use sake_winapi::args::Hwnd;
use sake_winapi::step::Answer;

use super::*;
use crate::testing::{no_strays, windows_of};

proptest! {
    #[test]
    fn a_window_answers_its_last_popup(root in 1_u32..4, last in 4_u32..8, gone in any::<bool>()) {
        let windows = windows_of(&[(Hwnd(root), 0)]);
        let mut popups = Popups::default();
        prop_assert_eq!(popups.activated(Hwnd(root), Hwnd(last)).hwnd(), Hwnd(last));
        if gone {
            popups.forget(Hwnd(last), Some(Hwnd(root)));
        }
        let view = View { windows: &windows, strays: no_strays(), popups: &popups };
        prop_assert_eq!(get_last_active_popup(view, (Hwnd(root),)), Ok(Answer::new(if gone { root } else { last })));
    }
}
