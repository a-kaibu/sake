//! 表に無い番号の答えの性質。

use proptest::prelude::*;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;

use super::{Handles, absent, own_window};
use crate::cases::User32Case;

/// 一覧の番号と IME のウィンドウの番号。
struct Held(u32, u32);

impl Handles for Held {
    fn combo_list(&self, hwnd: Hwnd) -> bool {
        hwnd.0 == self.0
    }

    fn ime_window(&self, hwnd: Hwnd) -> bool {
        hwnd.0 == self.1
    }
}

proptest! {
    /// 無いウィンドウの答えになるのは、どちらでもない番号だけ。
    #[test]
    fn only_unknown_handles_are_missing(list in 0..4u32, ime in 0..4u32, asked in 0..4u32) {
        let got = absent(&Held(list, ime), Hwnd(asked));
        let want = match (asked == list, asked == ime) {
            (true, _) => Err(User32Case::ComboListWindow),
            (false, true) => Err(User32Case::ImeWindowOtherUse),
            (false, false) => Ok(WinError::INVALID_WINDOW_HANDLE),
        };
        prop_assert_eq!(got, want);
    }
}

proptest! {
    #[test]
    fn only_the_calling_threads_window_is_own(thread in 1u32..4, known in any::<bool>()) {
        let windows = crate::testing::windows_of(&[(Hwnd(0x1_0010), 1)]);
        let hwnd = if known { Hwnd(0x1_0010) } else { Hwnd(0x1_0020) };
        let found = own_window(&windows, &crate::testing::no_strays(), (hwnd, crate::testing::thread_of(thread)));
        match found {
            Ok(Ok(_)) => prop_assert!(known && thread == 1),
            Ok(Err(answer)) => prop_assert!(!known && answer.value == 0),
            Err(_) => prop_assert!(known && thread != 1),
        }
    }
}
