use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Hwnd, ScrollBar};
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::word::TRUE;

use super::{Controls, View, get_scroll_info, get_scroll_pos, get_scroll_range};
use crate::scroll::{Range, Ranges, SIF_ALL, SIZE, Scrolls};
use crate::testing::{guest_of, memory_at, no_strays, windows_of};

struct NoControls;

impl Controls for NoControls {
    fn range(&self, _: Hwnd) -> Option<Range> {
        None
    }
}

const WINDOW: Hwnd = Hwnd(0x1001_0000);

fn held(pos: i32) -> Scrolls {
    let mut scrolls = Scrolls::default();
    scrolls.hold(WINDOW, Ranges { vertical: Range { min: 0, max: 100, page: 10, pos }, ..Ranges::DEFAULT });
    scrolls
}

proptest! {
    /// 覚えた位置を返す。
    #[test]
    fn a_held_position_is_answered(pos in 0i32..90) {
        let (windows, scrolls) = (windows_of(&[(WINDOW, 1)]), held(pos));
        let mut memory = BTreeMap::new();
        let view = View { windows: &windows, strays: no_strays(), scrolls: &scrolls, controls: &NoControls, guest: guest_of(&mut memory) };
        prop_assert!(get_scroll_pos(view, (WINDOW, ScrollBar(1))) == Ok(Answer::new(pos.cast_unsigned())));
    }

    /// 覚えの無いウィンドウには 0 と 0 を書く。
    #[test]
    fn a_missing_memory_writes_zeros(bar in 0u32..2) {
        let (windows, scrolls) = (windows_of(&[(WINDOW, 1)]), Scrolls::default());
        let mut memory = memory_at(0x100, &[7, 7]);
        let view = View { windows: &windows, strays: no_strays(), scrolls: &scrolls, controls: &NoControls, guest: guest_of(&mut memory) };
        let answer = get_scroll_range(view, (WINDOW, ScrollBar(bar), Va::new(0x100), Va::new(0x104)));
        prop_assert!(matches!(answer, Ok(given) if given.value == TRUE));
        prop_assert!(memory.get(&0x100).copied() == Some(0));
    }

    /// 範囲・ページ・位置を SCROLLINFO に書く。
    #[test]
    fn a_held_info_is_written(pos in 0i32..90) {
        let (windows, scrolls) = (windows_of(&[(WINDOW, 1)]), held(pos));
        let mut memory = memory_at(0x100, &[SIZE, SIF_ALL]);
        let view = View { windows: &windows, strays: no_strays(), scrolls: &scrolls, controls: &NoControls, guest: guest_of(&mut memory) };
        prop_assert!(get_scroll_info(view, (WINDOW, ScrollBar(1), Va::new(0x100))) == Ok(Answer::new(TRUE)));
        prop_assert!(memory.get(&0x114).copied() == Some(pos.to_le_bytes()[0]));
    }

    /// mask が尋ねない欄は、呼ぶ前のまま。
    #[test]
    fn only_the_asked_fields_are_written(pos in 0i32..90, mask in 0u32..0x20) {
        let (windows, scrolls) = (windows_of(&[(WINDOW, 1)]), held(pos));
        let mut memory = memory_at(0x100, &[SIZE, mask, 7, 7, 7, 7, 7]);
        let view = View { windows: &windows, strays: no_strays(), scrolls: &scrolls, controls: &NoControls, guest: guest_of(&mut memory) };
        let answer = get_scroll_info(view, (WINDOW, ScrollBar(1), Va::new(0x100)));
        prop_assert!(matches!(answer, Ok(given) if (given.value == TRUE) == (mask & SIF_ALL != 0)));
        for (at, flag, value) in [(0x108, 0x1, 0), (0x10c, 0x1, 100), (0x110, 0x2, 10), (0x114, 0x4, pos), (0x118, 0x10, pos)] {
            let expected = if mask & flag != 0 { value.to_le_bytes()[0] } else { 7 };
            prop_assert!(memory.get(&at).copied() == Some(expected));
        }
    }
}
