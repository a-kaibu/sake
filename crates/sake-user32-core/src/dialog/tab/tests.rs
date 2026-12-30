//! ダイアログの項目の並びの性質の試験。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_geom::Rect;
use sake_host::screen::Screen;
use sake_text::Wide;
use sake_winapi::args::{Bool32, Hwnd, Number};
use sake_winapi::guest::Guest;

use super::{Hidden, SYSTEM_BASE_UNITS, collected, get_dlg_item, get_next_dlg_tab_item, under};
use crate::dialog::calls::Items;
use crate::stray::Handles;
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

/// コンボボックスの一覧も IME のウィンドウも持たないハンドル。
struct Plain;

impl Handles for Plain {
    fn combo_list(&self, _: Hwnd) -> bool {
        false
    }

    fn ime_window(&self, _: Hwnd) -> bool {
        false
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 止まる子だけのダイアログで、番号の子が取れ、タブ順は子の並びを一周する。
    #[test]
    fn items_are_found_and_tabbed_around(count in 1_u32..6, from in 0_u32..6, previous: bool) {
        let dialog = Hwnd(2);
        let hwnds: Vec<Hwnd> = (0..count).map(|at| Hwnd(at.saturating_add(10))).collect();
        let mut windows = Windows::default();
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        windows.open(&mut surfaces, dialog, window(Family::Top, hwnds.clone()));
        for (&hwnd, id) in hwnds.iter().zip(100..) {
            windows.open(&mut surfaces, hwnd, window(Family::Child { parent: dialog, id }, Vec::new()));
        }
        let mut bytes = sake_ordered::BTreeMap::new();
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let at = from % count;
        let one = hwnds.iter().copied().cycle().skip(at as usize).next().unwrap();
        prop_assert_eq!(get_dlg_item(Items { windows: &windows, handles: &Plain, thread: thread_of(1), guest: Guest::new(&mut bytes, process) }, (dialog, Number(at.saturating_add(100)))).unwrap().value, one.0);
        let step = if previous { count.saturating_sub(1) } else { 1 };
        let beside = hwnds.iter().copied().cycle().skip((at.saturating_add(step) % count) as usize).next().unwrap();
        let answered = get_next_dlg_tab_item(Items { windows: &windows, handles: &Plain, thread: thread_of(1), guest: Guest::new(&mut bytes, process) }, (dialog, one, Bool32(u32::from(previous)))).unwrap();
        prop_assert_eq!(answered.value, beside.0);
    }
}

/// 系の基準の単位は横 8、縦 16。
#[test]
fn the_system_units_are_eight_by_sixteen() {
    assert_eq!((SYSTEM_BASE_UNITS & 0xFFFF, SYSTEM_BASE_UNITS >> 16), (8, 16));
}
