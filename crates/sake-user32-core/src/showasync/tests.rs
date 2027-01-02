//! ShowWindowAsync の性質。

use proptest::prelude::*;
use sake_winapi::args::{Hwnd, ShowCommand};
use sake_winapi::step::{Operation, Step};

use super::{Posting, ShowWindowAsync};
use crate::testing::{no_strays, thread_of, windows_of};

const WINDOW: Hwnd = Hwnd(0x1_0010);

proptest! {
    #[test]
    fn only_a_window_is_posted_to_its_thread(known in any::<bool>(), command in any::<u32>(), thread in 1u32..4) {
        let windows = windows_of(&[(WINDOW, thread)]);
        let hwnd = if known { WINDOW } else { Hwnd(0x1_0020) };
        let step = ShowWindowAsync::start(Posting { windows: &windows, strays: no_strays() }, (hwnd, ShowCommand(command)));
        let posted = matches!(step, Ok(Step::Ask(post, ())) if post.command == command && post.thread == thread_of(thread));
        prop_assert_eq!(posted, known);
        let failed = matches!(step, Ok(Step::Done(answer)) if answer.value == 0);
        prop_assert_eq!(failed, !known);
    }
}
