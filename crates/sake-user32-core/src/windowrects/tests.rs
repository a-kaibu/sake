use proptest::prelude::*;
use sake_geom::Rect;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::word::TRUE;

use super::{View, client_to_screen, get_client_rect, get_menu, get_window_rect, screen_to_client};
use crate::testing::{guest_of, memory_at, no_strays, windows_in};
use crate::window::Family;
use crate::windowmenu::WindowMenus;
use crate::windows::Windows;

const WINDOW: Hwnd = Hwnd(0x1001_0000);
const DESKTOP: Hwnd = Hwnd(0x0001_0010);

fn view<'a>(windows: &'a Windows, menus: &'a WindowMenus, memory: &'a mut sake_ordered::BTreeMap<u32, u8>) -> View<'a> {
    View { windows, strays: no_strays(), desktop: DESKTOP, screen: Rect { left: 0, top: 0, right: 1024, bottom: 768 }, menus, guest: guest_of(memory) }
}

fn one(family: Family) -> Windows {
    windows_in([(WINDOW, 1, family, Vec::new())])
}

proptest! {
    /// デスクトップは画面の全体。
    #[test]
    fn the_desktop_is_the_screen(x in 0u32..16) {
        let (windows, menus) = (one(Family::Top), WindowMenus::default());
        let mut memory = memory_at(0x100, &[x]);
        prop_assert!(get_window_rect(view(&windows, &menus, &mut memory), (DESKTOP, Va::new(0x100))) == Ok(Answer::new(TRUE)));
        prop_assert!(memory.get(&0x109).copied() == Some(4));
    }

    /// クライアントの長方形は原点から。
    #[test]
    fn a_client_rect_starts_at_the_origin(x in 0u32..16) {
        let (windows, menus) = (one(Family::Top), WindowMenus::default());
        let mut memory = memory_at(0x100, &[x]);
        prop_assert!(get_client_rect(view(&windows, &menus, &mut memory), (WINDOW, Va::new(0x100))) == Ok(Answer::new(TRUE)));
        prop_assert!(memory.get(&0x100).copied() == Some(0));
        prop_assert!(memory.get(&0x108).copied() == Some(1));
    }

    /// 画面へ直した点を戻すと元の点。
    #[test]
    fn a_point_round_trips(x in any::<u32>(), y in any::<u32>()) {
        let (windows, menus) = (one(Family::Top), WindowMenus::default());
        let mut memory = memory_at(0x100, &[x, y]);
        let before = memory.clone();
        prop_assert!(client_to_screen(view(&windows, &menus, &mut memory), (WINDOW, Va::new(0x100))) == Ok(Answer::new(TRUE)));
        prop_assert!(screen_to_client(view(&windows, &menus, &mut memory), (WINDOW, Va::new(0x100))) == Ok(Answer::new(TRUE)));
        prop_assert!(memory == before);
    }

    /// 子のウィンドウのメニューの欄は子の番号。
    #[test]
    fn a_child_answers_its_id(id in any::<u32>()) {
        let (windows, menus) = (one(Family::Child { parent: Hwnd(0x1001_0004), id }), WindowMenus::default());
        let mut memory = memory_at(0x100, &[]);
        prop_assert!(get_menu(view(&windows, &menus, &mut memory), (WINDOW,)) == Ok(Answer::new(id)));
    }
}
