use proptest::prelude::*;
use sake_geom::Rect;
use sake_winapi::args::Hwnd;

use super::WindowMenus;
use crate::menu::{Item, Menu, Menus};

#[derive(Clone, Copy, Debug)]
enum Call {
    Put(u32, Option<u32>),
    Lay(u32, i32),
    Forget(u32),
}

fn calls() -> impl Strategy<Value = Vec<Call>> {
    let call = prop_oneof![
        (0_u32..4, proptest::option::of(1_u32..4)).prop_map(|(hwnd, menu)| Call::Put(hwnd, menu)),
        (0_u32..4, any::<i32>()).prop_map(|(hwnd, edge)| Call::Lay(hwnd, edge)),
        (1_u32..4).prop_map(Call::Forget),
    ];
    proptest::collection::vec(call, 0..64)
}

proptest! {
    #[test]
    fn the_rows_follow_a_map(calls in calls()) {
        let mut menus = WindowMenus::default();
        let mut model: std::collections::BTreeMap<u32, (u32, Vec<Rect<i32>>)> = std::collections::BTreeMap::new();
        for call in calls {
            match call {
                Call::Put(hwnd, menu) => {
                    let before = match menu {
                        Some(handle) => model.insert(hwnd, (handle, Vec::new())),
                        None => model.remove(&hwnd),
                    };
                    prop_assert_eq!(menus.put(Hwnd(hwnd), menu), before.map(|row| row.0));
                }
                Call::Lay(hwnd, edge) => {
                    let items = [Rect { left: edge, top: edge, right: edge, bottom: edge }];
                    menus.lay(Hwnd(hwnd), items.into());
                    if let Some(row) = model.get_mut(&hwnd) {
                        row.1 = items.into();
                    }
                }
                Call::Forget(menu) => {
                    menus.forget_layout(menu);
                    for row in model.values_mut().filter(|row| row.0 == menu) {
                        row.1.clear();
                    }
                }
            }
            for hwnd in 0..4 {
                let row = model.get(&hwnd);
                prop_assert_eq!(menus.has(Hwnd(hwnd)), row.is_some());
                prop_assert_eq!(menus.handle(Hwnd(hwnd)), row.map(|row| row.0));
                prop_assert_eq!(menus.of(Hwnd(hwnd)).map(|placed| placed.items.to_vec()), row.map(|row| row.1.clone()));
            }
            for menu in 1..4 {
                let held = model.values().any(|row| row.0 == menu);
                prop_assert_eq!(menus.holds(menu), held);
            }
        }
    }
}

proptest! {
    #[test]
    fn a_row_shows_only_when_its_menu_has_items(items in 0usize..4, placed in any::<bool>()) {
        let mut menus = Menus::default();
        let menu = Menu { items: vec![Item::default(); items], ..Menu::default() };
        let handle = menus.insert(menu).map(core::num::NonZeroU32::get);
        prop_assert!(handle.is_some());
        let mut rows = WindowMenus::default();
        prop_assert_eq!(rows.put(Hwnd(1), handle.filter(|_| placed)), None);
        prop_assert_eq!(rows.drawn(&menus, Hwnd(1)), placed && items > 0);
    }
}
