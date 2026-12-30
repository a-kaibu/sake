//! 語の関数の性質。

use proptest::prelude::*;
use sake_winapi::args::{Hwnd, Index, Number};

use super::{GWL_USERDATA, View, get_window_word, set_window_word};
use crate::childpoint::Controls;
use crate::testing::{no_strays, windows_of};
use crate::windowwords::WindowWords;

/// どれもコントロールでない。
struct Plain;

impl Controls for Plain {
    fn is_control(&self, _: Hwnd) -> bool {
        false
    }

    fn is_group_box(&self, _: Hwnd) -> bool {
        false
    }
}

proptest! {
    /// 利用者の値の下の語は、書いた語が読め、前の語が返る。
    #[test]
    fn words_are_exchanged_in_place(first in any::<u16>(), second in any::<u16>()) {
        let mut windows = windows_of(&[(Hwnd(8), 1)]);
        let mut words = WindowWords::default();
        let mut call = |value: Option<u16>| {
            let view = View { windows: &mut windows, strays: no_strays(), controls: &Plain, desktop: Hwnd(4), words: &mut words };
            let at = (Hwnd(8), Index(GWL_USERDATA));
            let answer = match value {
                Some(value) => set_window_word(view, (at.0, at.1, Number(u32::from(value)))),
                None => get_window_word(view, at),
            };
            answer.ok().map(|answer| answer.value)
        };
        let answers = [call(Some(first)), call(Some(second)), call(None)];
        prop_assert_eq!(answers, [Some(0), Some(u32::from(first)), Some(u32::from(second))]);
    }
}
