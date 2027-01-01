//! OpenIcon と CloseWindow の性質。

use proptest::prelude::*;
use sake_geom::Rect;
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Halt, Operation, Step};

use super::{CloseWindow, Iconize, Iconizing, OpenIcon};
use crate::iconic::{Iconics, Order};
use crate::testing::{no_strays, thread_of, visible_window};

const WINDOW: Hwnd = Hwnd(0x1_0010);

/// 見えるウィンドウと、`minimized` なら最小化の控えがある状態で、`Op` を始める。
fn started<Op: for<'a> Operation<State<'a> = Iconizing<'a>, Args = (Hwnd,), Ask = Iconize, Next = ()>>(minimized: bool, hwnd: Hwnd, thread: u32) -> Result<Step<Iconize, ()>, Halt> {
    let windows = visible_window(WINDOW, sake_geom::Point { x: 10, y: 10 });
    let mut iconics = Iconics::default();
    if minimized {
        iconics.park(WINDOW, Rect { left: 0, top: 0, right: 1, bottom: 1 }, Order::Kept);
    }
    Op::start(Iconizing { windows: &windows, strays: no_strays(), iconics: &iconics, thread: thread_of(thread) }, (hwnd,))
}

proptest! {
    #[test]
    fn only_a_minimized_window_is_restored(minimized in any::<bool>(), thread in 1u32..3) {
        let step = started::<OpenIcon>(minimized, WINDOW, thread);
        match step {
            Ok(Step::Ask(ask, ())) => prop_assert!(minimized && thread == 1 && ask == Iconize::Restore(WINDOW)),
            Ok(Step::Done(answer)) => prop_assert!(!minimized && thread == 1 && answer.value == 1),
            Err(_) => prop_assert_ne!(thread, 1),
        }
    }

    #[test]
    fn a_minimized_window_is_not_minimized_again(minimized in any::<bool>(), absent in any::<bool>()) {
        let hwnd = if absent { Hwnd(0x1_0020) } else { WINDOW };
        let step = started::<CloseWindow>(minimized, hwnd, 1);
        match step {
            Ok(Step::Ask(ask, ())) => prop_assert!(!minimized && !absent && ask == Iconize::Minimize(WINDOW)),
            Ok(Step::Done(answer)) => prop_assert!(absent && answer.value == 0),
            Err(_) => prop_assert!(minimized && !absent),
        }
    }
}
