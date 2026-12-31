use proptest::prelude::*;
use kome::ThreadId;
use sake_geom::Point;
use sake_geom::Rect;
use sake_winapi::args::{Coord, Hwnd};
use sake_winapi::step::{Halt, Operation, Step};

use super::{Asked, HTTRANSPARENT, HitTest, View, WindowFromPoint};
use crate::insets::Insets;
use crate::testing::{thread_of, visible_windows};
use crate::window::DESKTOP;
use crate::windows::Windows;

const SCREEN: Rect<i32> = Rect { left: 0, top: 0, right: 640, bottom: 480 };
const INSETS: Insets = Insets { border: 3, top: 22, edge: 0 };

fn view(windows: &Windows, stack: Vec<Hwnd>, thread: ThreadId) -> View<'_> {
    View { screen: SCREEN, stack, windows, thread, fixed: Ok(INSETS), sizing: INSETS }
}

proptest! {
    /// 画面の外の点は NULL、当たるウィンドウが無ければデスクトップ。
    #[test]
    fn a_point_outside_every_window_is_the_desktop(x in -50_i32..700, y in -50_i32..530) {
        let windows = Windows::default();
        let started = WindowFromPoint::start(view(&windows, Vec::new(), thread_of(1)), (Coord(x), Coord(y)));
        let Ok(Step::Done(answer)) = started else { return Err(TestCaseError::fail("尋ねた")) };
        let expected = if (0..640).contains(&x) && (0..480).contains(&y) { DESKTOP } else { 0 };
        prop_assert_eq!(answer.value, expected);
    }

    /// 自分のスレッドのクライアントの点は手続きに尋ね、HTTRANSPARENT なら次へ、他は答える。
    #[test]
    fn the_procedure_may_pass_the_point_through(x in 100_i32..200, y in 100_i32..200, result in prop_oneof![Just(HTTRANSPARENT), 0_u32..3]) {
        let top = Hwnd(0x0001_0020);
        let under = Hwnd(0x0001_0022);
        let thread = thread_of(1);
        let windows = visible_windows(&[top, under], Point { x: 300, y: 300 });
        let stack = vec![top, under];
        let started = WindowFromPoint::start(view(&windows, stack.clone(), thread), (Coord(x), Coord(y)));
        let Ok(Step::Ask(HitTest { hwnd, .. }, asked)) = started else { return Err(TestCaseError::fail("尋ねない")) };
        prop_assert_eq!(hwnd, top);
        let next = WindowFromPoint::resume(view(&windows, stack, thread), Asked { hwnd: top, x: asked.x, y: asked.y }, result);
        match next {
            Ok(Step::Ask(HitTest { hwnd, .. }, _)) => prop_assert!(result == HTTRANSPARENT && hwnd == under),
            Ok(Step::Done(answer)) => prop_assert!(result != HTTRANSPARENT && answer.value == top.0),
            Err(Halt::Fault(_) | Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_)) => return Err(TestCaseError::fail("止まった")),
        }
    }
}
