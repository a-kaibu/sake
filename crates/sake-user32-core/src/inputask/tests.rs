use proptest::prelude::*;
use sake_geom::Point;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Coord, Hwnd, VirtualKey};
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::word::{FALSE, TRUE};

use super::{Active, Foreground, get_active_window, get_async_key_state, get_cursor_pos, get_foreground_window, get_key_state, pt_in_rect};
use crate::dialog::end::OTHER_APP_WINDOW;
use sake_input_core::key::Vk;
use crate::keys::Keys;
use crate::testing::{guest_of, memory_at, thread_of, windows_of};

proptest! {
    /// 列の無いスレッドのキーは上がっている。
    #[test]
    fn a_key_without_a_queue_is_up(vk in 0u32..256) {
        prop_assert!(get_key_state(None, (VirtualKey(vk),)) == Ok(Answer::new(0)));
    }

    /// 押されたことは一度だけ知らせる。
    #[test]
    fn a_press_is_reported_once(vk in 1u8..=254) {
        let mut keys = Keys::default();
        keys.press_async(Vk(vk), None, true);
        let first = get_async_key_state(&mut keys, (VirtualKey(u32::from(vk)),));
        let second = get_async_key_state(&mut keys, (VirtualKey(u32::from(vk)),));
        prop_assert!(matches!(first, Ok(given) if given.value == 0xFFFF_8001));
        prop_assert!(matches!(second, Ok(given) if given.value == 0xFFFF_8000));
    }

    /// カーソルの位置を書く。
    #[test]
    fn the_cursor_is_written(x in any::<i32>(), y in any::<i32>()) {
        let mut memory = memory_at(0x100, &[]);
        let answer = get_cursor_pos((Point { x, y }, guest_of(&mut memory)), (Va::new(0x100),));
        prop_assert!(answer == Ok(Answer::new(TRUE)));
        prop_assert!(memory.get(&0x104).copied() == Some(y.to_le_bytes()[0]));
    }

    /// 呼んだスレッドのウィンドウの活性だけを知らせる。
    #[test]
    fn only_the_callers_active_window_is_told(owner in 1u32..3) {
        let hwnd = Hwnd(0x1001_0000);
        let windows = windows_of(&[(hwnd, owner)]);
        let view = Active { active: Some(hwnd), windows: &windows, thread: thread_of(1) };
        let told = if owner == 1 { hwnd.0 } else { 0 };
        prop_assert!(get_active_window(view, ()) == Ok(Answer::new(told)));
    }

    /// 前面のウィンドウが無ければ他のアプリのウィンドウ。
    #[test]
    fn the_front_window_or_another_apps(front in prop::option::of(1u32..100)) {
        let view = Foreground { coming: false, focused: true, front: front.map(Hwnd) };
        prop_assert!(get_foreground_window(view, ()) == Ok(Answer::new(front.unwrap_or(OTHER_APP_WINDOW))));
    }

    /// 左と上を含み、右と下を含まない。
    #[test]
    fn a_point_is_inside_the_half_open_rect(x in -5i32..15, y in -5i32..15) {
        let mut memory = BTreeMap::new();
        memory.extend(memory_at(0x100, &[0, 0, 10, 10]));
        let answer = pt_in_rect(guest_of(&mut memory), (Va::new(0x100), Coord(x), Coord(y)));
        let inside = (0..10).contains(&x) && (0..10).contains(&y);
        let told = if inside { TRUE } else { FALSE };
        prop_assert!(answer == Ok(Answer::new(told)));
    }
}
