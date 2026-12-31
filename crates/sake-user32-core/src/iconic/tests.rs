//! 最小化の控えと GetWindowPlacement の性質。

use proptest::prelude::*;
use sake_geom::Rect;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;

use crate::cases::User32Case;
use super::{Asked, Iconics, Order, Parked, Placed, Placing, View, get_window_placement, hidden_target, placement};
use crate::testing::{guest_of, memory_at, no_strays, windows_of};

fn rect() -> impl Strategy<Value = Rect<i32>> {
    any::<[i32; 4]>().prop_map(|[left, top, right, bottom]| Rect { left, top, right, bottom })
}

proptest! {
    /// 置き場所は、最小化している間だけ前の長方形で、一度でも最小化していれば最小化の位置が画面の外になる。
    #[test]
    fn the_placement_remembers_the_minimizing(window in rect(), normal in rect()) {
        let told = |show: u32, least: u32, Rect { left, top, right, bottom }: Rect<i32>| {
            [44, 0, show, least, least, u32::MAX, u32::MAX, left.cast_unsigned(), top.cast_unsigned(), right.cast_unsigned(), bottom.cast_unsigned()]
        };
        prop_assert_eq!(placement(None, window), told(1, u32::MAX, window));
        prop_assert_eq!(placement(Some(Parked::Restored), window), told(1, 0xFFFF_8300, window));
        prop_assert_eq!(placement(Some(Parked::Minimized { normal, order: Order::Kept }), window), told(2, 0xFFFF_8300, normal));
    }
}

proptest! {
    /// 隠れたウィンドウは拒む。
    #[test]
    fn a_placement_is_written_for_a_top_window(length in prop_oneof![Just(44u32), 0u32..50]) {
        let windows = windows_of(&[(Hwnd(8), 1)]);
        let mut memory = memory_at(0x1_0000, &[length]);
        let view = View { windows: &windows, strays: no_strays(), iconics: &Iconics::default(), guest: guest_of(&mut memory) };
        prop_assert_eq!(get_window_placement(view, (Hwnd(8), Va::new(0x1_0000))).is_ok(), length == 44);
    }
}

proptest! {
    /// 控えは最小化している間だけ真で、番号の小さいものが初めに戻り、忘れると消える。
    #[test]
    fn the_records_follow_park_and_unpark(steps in proptest::collection::vec((1u32..4, 0u8..3), 0..12)) {
        let mut iconics = Iconics::default();
        let mut model = std::collections::BTreeMap::new();
        for (hwnd, step) in steps {
            match step {
                0 => {
                    iconics.park(Hwnd(hwnd), Rect { left: 0, top: 0, right: 1, bottom: 1 }, Order::Kept);
                    model.insert(hwnd, true);
                }
                1 => {
                    iconics.unpark(Hwnd(hwnd));
                    model.insert(hwnd, false);
                }
                _ => {
                    iconics.forget(Hwnd(hwnd));
                    model.remove(&hwnd);
                }
            }
            prop_assert_eq!(iconics.minimized(Hwnd(hwnd)), model.get(&hwnd) == Some(&true));
            prop_assert_eq!(iconics.first_minimized(), model.iter().find(|(_, parked)| **parked).map(|(hwnd, _)| Hwnd(*hwnd)));
        }
    }
}

proptest! {
    /// 見えない最上位のウィンドウだけが、SW_HIDE と SW_SHOWNORMAL の置き場を受ける。
    #[test]
    fn only_a_hidden_top_window_takes_a_placement(show in 0u32..3, flags in 0u32..2, left in -100i32..100, width in 0i32..100) {
        let windows = windows_of(&[(Hwnd(8), 1)]);
        let asked = Asked { flags, show, ends: [u32::MAX; 4], normal: Rect { left, top: 1, right: left.saturating_add(width), bottom: 3 } };
        let got = hidden_target(Placed { windows: &windows, hwnd: Hwnd(8) }, asked);
        prop_assert_eq!(got, if show < 2 && flags == 0 { Ok(Placing { given: [left, 1, width, 2], show: show == 1 }) } else { Err(User32Case::PlacementOtherWindow) });
        prop_assert_eq!(hidden_target(Placed { windows: &windows, hwnd: Hwnd(9) }, asked), Err(User32Case::PlacementOtherWindow));
    }
}
