use proptest::prelude::*;
use sake_winapi::args::{Bool32, Flags, Hmenu, Hwnd, MenuItem};
use sake_winapi::step::Answer;
use sake_winapi::word::{FALSE, TRUE};

use super::*;
use crate::menu::{Item, Menu};
use crate::testing::{no_strays, windows_in};
use crate::window::Family;

const WINDOW: Hwnd = Hwnd(0x20);
const OVERLAPPED: u32 = WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_VISIBLE;

proptest! {
    #[test]
    fn a_window_takes_one_system_menu(times in 1_usize..4) {
        let mut windows = windows_in([(WINDOW, 1, Family::Top, Vec::new())]);
        if let Some(window) = windows.get_mut(WINDOW) {
            window.style = OVERLAPPED;
        }
        let mut menus = Menus::default();
        let ask = |menus: &mut Menus, revert: u32| get_system_menu(Asking { windows: &windows, strays: no_strays(), menus }, (WINDOW, Bool32(revert)));
        let first = ask(&mut menus, FALSE);
        for _ in 0..times {
            prop_assert_eq!(ask(&mut menus, FALSE), first);
        }
        prop_assert_eq!(ask(&mut menus, TRUE), Ok(Answer::new(0)));
        prop_assert!(menus.system_of(WINDOW).is_none());
    }

    #[test]
    fn removing_keeps_the_submenu_and_deleting_destroys_it(id in 1_u32..0xFFFF, keep in any::<bool>()) {
        let mut menus = Menus::default();
        let sub = menus.insert(Menu::default()).map(core::num::NonZeroU32::get);
        prop_assert!(sub.is_some());
        let item = Item { id, sub, ..Item::default() };
        let menu = menus.insert(Menu { items: vec![item], ..Menu::default() }).map(core::num::NonZeroU32::get);
        prop_assert!(menu.is_some());
        let mut bars = WindowMenus::default();
        let args = (Hmenu(menu.unwrap_or_default()), MenuItem(id), Flags(0));
        let view = Removing { menus: &mut menus, bars: &mut bars };
        let done = if keep { remove_menu(view, args) } else { delete_menu(view, args) };
        prop_assert_eq!(done, Ok(Answer::new(TRUE)));
        let kept = menus.get(sub.unwrap_or_default()).is_some();
        prop_assert_eq!(kept, keep);
    }
}
