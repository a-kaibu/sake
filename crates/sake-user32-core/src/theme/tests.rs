//! SetWindowTheme の性質。

use proptest::prelude::*;
use sake_geom::Point;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Operation, Step};

use super::{Changed, E_HANDLE, Returning, SetWindowTheme, View};
use crate::props::WindowProps;
use crate::testing::{guest_of, memory_at, thread_of, visible_window};

const AT: u32 = 0x1000;

proptest! {
    /// 名前があれば印を置いて手続きを一度呼び、NULL なら外す。無いウィンドウは E_HANDLE。
    #[test]
    fn a_name_marks_the_window_and_asks_once(named in any::<bool>(), present in any::<bool>(), unit in 1u16..0x80) {
        let hwnd = Hwnd(2);
        let windows = visible_window(hwnd, Point { x: 10, y: 10 });
        let mut props = WindowProps::default();
        let mut memory: BTreeMap<u32, u8> = memory_at(AT, &[u32::from(unit)]);
        let view = View { windows: &windows, props: &mut props, thread: thread_of(1), guest: guest_of(&mut memory) };
        let target = if present { hwnd } else { Hwnd(9) };
        let app = Va::new(if named { AT } else { 0 });
        let started = SetWindowTheme::start(view, (target, app, Va::new(0)));
        if present {
            let proc_addr = windows.get(&hwnd).map(|window| window.proc_addr);
            let asked = matches!(started, Ok(Step::Ask(Changed { hwnd: to, target }, Returning)) if to == hwnd && Some(target) == proc_addr);
            prop_assert!(asked);
            prop_assert_eq!(!props.of(hwnd).is_empty(), named);
        } else {
            prop_assert_eq!(started, Ok(Step::Done(Answer::new(E_HANDLE))));
            prop_assert!(props.of(hwnd).is_empty());
        }
    }
}
