use proptest::prelude::*;
use sake_winapi::args::Hwnd;

use super::{Cues, Reframing, WindowMarks};
use crate::pointer::{Moves, Travel};

/// 表への一つの操作。
#[derive(Clone, Copy, Debug)]
enum Op {
    Cues(u8, bool),
    Shutdown(u8, bool),
    Status(u8, bool),
    Sizing(u8, bool),
    Shown(u8),
    Owner(u8, bool),
    Deactivated(u8, i32),
    Forget(u8),
}

fn op() -> impl Strategy<Value = Op> {
    let hwnd = 0..3_u8;
    prop_oneof![
        (hwnd.clone(), any::<bool>()).prop_map(|(hwnd, value)| Op::Cues(hwnd, value)),
        (hwnd.clone(), any::<bool>()).prop_map(|(hwnd, value)| Op::Shutdown(hwnd, value)),
        (hwnd.clone(), any::<bool>()).prop_map(|(hwnd, value)| Op::Status(hwnd, value)),
        (hwnd.clone(), any::<bool>()).prop_map(|(hwnd, value)| Op::Sizing(hwnd, value)),
        (hwnd.clone(), any::<i32>()).prop_map(|(hwnd, x)| Op::Deactivated(hwnd, x)),
        hwnd.clone().prop_map(Op::Shown),
        (hwnd.clone(), any::<bool>()).prop_map(|(hwnd, value)| Op::Owner(hwnd, value)),
        hwnd.prop_map(Op::Forget),
    ]
}

/// 模型の一つのウィンドウ: 六つの印、活性でなくなった回数と、その時の右への動き。
#[derive(Clone, Copy, Default)]
struct Window {
    cues: (bool, bool),
    shutdown: bool,
    status: bool,
    sizing: bool,
    shown: bool,
    owner: bool,
    losses: u32,
    x: i32,
}

proptest! {
    /// 表は、ウィンドウごとの記録をそのまま持つ模型と同じに振る舞う。
    #[test]
    fn the_marks_follow_the_window_records(ops in prop::collection::vec(op(), 0..60)) {
        let mut table = WindowMarks::default();
        let mut model = [Window::default(); 3];
        for op in ops {
            match op {
                Op::Cues(hwnd, value) => {
                    table.set_cues(Hwnd(u32::from(hwnd)), Cues { focus: value, accel: !value });
                    model[usize::from(hwnd)].cues = (value, !value);
                }
                Op::Shutdown(hwnd, value) => {
                    table.set_shutdown_reason(Hwnd(u32::from(hwnd)), value);
                    model[usize::from(hwnd)].shutdown = value;
                }
                Op::Status(hwnd, value) => {
                    let old = core::mem::replace(&mut model[usize::from(hwnd)].status, value);
                    prop_assert_eq!(table.set_ime_status_open(Hwnd(u32::from(hwnd)), value), old);
                }
                Op::Sizing(hwnd, value) => {
                    table.set_size_pending(Hwnd(u32::from(hwnd)), value);
                    model[usize::from(hwnd)].sizing = value;
                }
                Op::Shown(hwnd) => {
                    table.set_shown(Hwnd(u32::from(hwnd)));
                    model[usize::from(hwnd)].shown = true;
                }
                Op::Owner(hwnd, value) => {
                    table.set_hidden_by_owner(Hwnd(u32::from(hwnd)), value);
                    model[usize::from(hwnd)].owner = value;
                }
                Op::Deactivated(hwnd, x) => {
                    let window = &mut model[usize::from(hwnd)];
                    window.losses = window.losses.saturating_add(1);
                    window.x = x;
                    let moves = Moves { all: Travel { x, y: 0, wheel: 0 }, device: Travel::default() };
                    prop_assert_eq!(table.deactivated(Hwnd(u32::from(hwnd)), moves), Some(window.losses));
                }
                Op::Forget(hwnd) => {
                    table.forget(Hwnd(u32::from(hwnd)));
                    model[usize::from(hwnd)] = Window::default();
                }
            }
            for (hwnd, window) in (0..3_u32).zip(&model) {
                let hwnd = Hwnd(hwnd);
                prop_assert_eq!((table.cues(hwnd), table.shutdown_reason(hwnd), table.ime_status_open(hwnd)), (Cues { focus: window.cues.0, accel: window.cues.1 }, window.shutdown, window.status));
                prop_assert_eq!((table.size_pending(hwnd), table.shown_once(hwnd), table.hidden_by_owner(hwnd)), (window.sizing, window.shown, window.owner));
                prop_assert_eq!((table.deactivations(hwnd), table.left(hwnd).all.x), (window.losses, window.x));
            }
        }
    }
}

proptest! {
    /// 覚えた作り直しは、そのウィンドウから一度だけ取り出せる。
    #[test]
    fn the_reframing_is_taken_once(hwnd in 0u32..4, left in any::<bool>()) {
        let mut marks = WindowMarks::default();
        let form = if left { Reframing::Left } else { Reframing::Entered };
        marks.set_reframing(Hwnd(hwnd), form);
        prop_assert_eq!(marks.take_reframing(Hwnd(hwnd.wrapping_add(1))), None);
        prop_assert_eq!(marks.take_reframing(Hwnd(hwnd)), Some(form));
        prop_assert_eq!(marks.take_reframing(Hwnd(hwnd)), None);
    }
}
