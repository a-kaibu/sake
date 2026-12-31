//! GetCapture の性質。

use proptest::prelude::*;
use sake_winapi::args::Hwnd;

use super::{Capturing, ReleaseCapture, SetCapture, View, get_capture};
use crate::testing::visible_window;
use sake_geom::Point;
use sake_winapi::step::{Operation, Step};

proptest! {
    /// 捕まえているウィンドウをそのまま答える。
    #[test]
    fn the_captured_window_is_answered(hwnd in proptest::option::of(1u32..)) {
        let view = View { capture: hwnd.map(Hwnd) };
        let answer = get_capture(view, ()).ok().map(|answer| answer.value);
        prop_assert_eq!(answer, Some(hwnd.unwrap_or(0)));
    }
}

proptest! {
    /// 捕まえは前のウィンドウを返して替え、外すと捕まえは無くなる。
    #[test]
    fn a_capture_returns_the_previous_window(previous in proptest::option::of(3u32..100)) {
        let windows = visible_window(Hwnd(2), Point { x: 10, y: 10 });
        let mut capture = previous.map(Hwnd);
        let thread = windows.get(&Hwnd(2)).map(|window| window.thread).unwrap();
        let view = Capturing { windows: &windows, capture: &mut capture, thread };
        let step = SetCapture::start(view, (Hwnd(2),));
        let value = previous.unwrap_or(0);
        let asked = matches!(step, Ok(Step::Ask(ask, next)) if ask.lost == previous.map(Hwnd) && ask.value == value && next == value);
        prop_assert!(asked);
        prop_assert_eq!(capture, Some(Hwnd(2)));
        let released = ReleaseCapture::start(Capturing { windows: &windows, capture: &mut capture, thread }, ());
        let lost = matches!(released, Ok(Step::Ask(ask, ())) if ask.lost == Some(Hwnd(2)));
        prop_assert!(lost);
        prop_assert_eq!(capture, None);
    }
}
