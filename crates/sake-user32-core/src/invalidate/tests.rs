//! 更新の領域の性質。

use proptest::prelude::*;
use sake_geom::Point;
use sake_raster::gdi::region::Area;
use sake_winapi::args::{Bool32, Hwnd};
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::word::{FALSE, TRUE};

use super::{Screens, View, client_area, get_update_rect, invalidate_rect, update_sides, validate_rect};
use crate::paints::Paints;
use crate::testing::{guest_of, memory_at, no_strays, thread_of, visible_window};
use crate::windows::Windows;

const RECT: u32 = 0x0001_0000;
const WINDOW: Hwnd = Hwnd(2);

struct NoScreen;

impl Screens for NoScreen {
    fn is_screen(&self, _: Hwnd) -> bool {
        false
    }
}

fn view<'a>(windows: &'a Windows, paints: &'a mut Paints, memory: &'a mut sake_ordered::BTreeMap<u32, u8>) -> View<'a> {
    View { windows, paints, strays: no_strays(), screens: &NoScreen, thread: thread_of(1), guest: guest_of(memory) }
}

proptest! {
    /// 足した矩形はクライアントに切り詰めた範囲になり、全体を減らせば空になる。
    #[test]
    fn a_rectangle_is_clipped_to_the_client(left in -50_i32..50, top in -50_i32..50, right in -50_i32..50, bottom in -50_i32..50) {
        let windows = visible_window(WINDOW, Point { x: 40, y: 30 });
        let mut paints = Paints::default();
        paints.open(WINDOW);
        let words = [left, top, right, bottom].map(i32::cast_unsigned);
        let mut memory = memory_at(RECT, &words);
        let added = invalidate_rect(view(&windows, &mut paints, &mut memory), (WINDOW, Va::new(RECT), Bool32(0)));
        prop_assert!(added == Ok(Answer::new(TRUE)));
        let client = client_area(&windows, WINDOW).ok();
        let asked = Area { left: left.min(right).into(), top: top.min(bottom).into(), right: left.max(right).into(), bottom: top.max(bottom).into() };
        let wanted = client.map(|client| asked.intersect(client)).filter(|area| !area.is_empty());
        let told = if wanted.is_some() { TRUE } else { FALSE };
        let got = get_update_rect(view(&windows, &mut paints, &mut memory), (WINDOW, Va::new(RECT), Bool32(0)));
        prop_assert!(got == Ok(Answer::new(told)));
        let sides: Vec<u8> = update_sides(wanted).unwrap_or_default().iter().flat_map(|side| side.to_le_bytes()).collect();
        let written: Vec<u8> = (RECT..RECT + 16).filter_map(|at| memory.get(&at).copied()).collect();
        prop_assert!(written == sides);
        prop_assert!(validate_rect(view(&windows, &mut paints, &mut memory), (WINDOW, Va::new(0))) == Ok(Answer::new(TRUE)));
        prop_assert!(paints.get(WINDOW).is_some_and(|paint| paint.update.bounds().is_none()));
    }
}
