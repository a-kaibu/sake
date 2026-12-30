//! 点の下の子の関数の性質。

use proptest::prelude::*;
use sake_geom::Rect;
use sake_winapi::args::{Coord, Flags, Hwnd};

use super::{Controls, View, child_window_from_point, child_window_from_point_ex, real_child_window_from_point};
use crate::testing::{no_strays, windows_in};
use crate::window::Family;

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
    /// 親の 1 画素の中の点だけが、見えない子 (飛ばさなければ) か親を答える。
    #[test]
    fn children_are_found_by_point(x in -2i32..3, y in -2i32..3) {
        let windows = windows_in([(Hwnd(8), 1, Family::Top, vec![Hwnd(10)]), (Hwnd(10), 1, Family::Child { parent: Hwnd(8), id: 1 }, Vec::new())]);
        let view = || View { windows: &windows, strays: no_strays(), controls: &Plain, desktop: Hwnd(4), desktop_rect: Rect { left: 0, top: 0, right: 1, bottom: 1 } };
        let inside = (x, y) == (0, 0);
        let at = (Hwnd(8), Coord(x), Coord(y));
        let first = child_window_from_point(view(), at).ok().map(|answer| answer.value);
        prop_assert_eq!(first, Some(if inside { 10 } else { 0 }));
        let skipped = child_window_from_point_ex(view(), (Hwnd(8), Coord(x), Coord(y), Flags(1))).ok().map(|answer| answer.value);
        prop_assert_eq!(skipped, Some(if inside { 8 } else { 0 }));
        let real = real_child_window_from_point(view(), at).ok().map(|answer| answer.value);
        prop_assert_eq!(real, skipped);
    }
}
