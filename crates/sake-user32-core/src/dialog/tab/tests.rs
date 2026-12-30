//! ダイアログの項目の並びの性質の試験。

use proptest::prelude::*;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_geom::Rect;
use sake_host::screen::Screen;
use sake_text::Wide;
use sake_winapi::args::Hwnd;

use super::{Hidden, SYSTEM_BASE_UNITS, collected, under};
use crate::testing::thread_of;
use crate::window::{Family, Life, NewWindow};
use crate::windows::Windows;

/// 家族が `family` で子の並びが `children` の、使えるウィンドウ。
fn window(family: Family, children: Vec<Hwnd>) -> NewWindow {
    let at = Rect { left: 0, top: 0, right: 1, bottom: 1 };
    NewWindow { atom: 0xC001, thread: thread_of(1), proc_addr: 0, style: 0x1001_0000, ex_style: 0, instance: 0, window: at, client: at, visible: true, text: Wide::default(), life: Life::Alive, family, children }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 中を並べる親の無いダイアログの並びは、子の並びそのもので、どれも親の下にある。
    #[test]
    fn a_tree_of_plain_children_lists_itself(count in 0_u32..6) {
        let dialog = Hwnd(2);
        let hwnds: Vec<Hwnd> = (0..count).map(|at| Hwnd(at.saturating_add(10))).collect();
        let mut windows = Windows::default();
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        windows.open(&mut surfaces, dialog, window(Family::Top, hwnds.clone()));
        for &hwnd in &hwnds {
            windows.open(&mut surfaces, hwnd, window(Family::Child { parent: dialog, id: 1 }, Vec::new()));
        }
        let (found, stops) = collected(&windows, dialog, Hidden::Leaf).unwrap();
        prop_assert_eq!(&found, &hwnds);
        prop_assert!(stops.iter().all(|stop| *stop));
        prop_assert!(hwnds.iter().all(|&hwnd| under(&windows, hwnd, dialog) && !under(&windows, dialog, hwnd)));
    }
}

/// 系の基準の単位は横 8、縦 16。
#[test]
fn the_system_units_are_eight_by_sixteen() {
    assert_eq!((SYSTEM_BASE_UNITS & 0xFFFF, SYSTEM_BASE_UNITS >> 16), (8, 16));
}
