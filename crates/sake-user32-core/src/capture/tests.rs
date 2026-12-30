//! GetCapture の性質。

use proptest::prelude::*;
use sake_winapi::args::Hwnd;

use super::{View, get_capture};

proptest! {
    /// 捕まえているウィンドウをそのまま答える。
    #[test]
    fn the_captured_window_is_answered(hwnd in proptest::option::of(1u32..)) {
        let view = View { capture: hwnd.map(Hwnd) };
        let answer = get_capture(view, ()).ok().map(|answer| answer.value);
        prop_assert_eq!(answer, Some(hwnd.unwrap_or(0)));
    }
}
