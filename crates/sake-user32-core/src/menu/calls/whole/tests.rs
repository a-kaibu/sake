//! メニュー全体の欄の関数の性質。

use proptest::prelude::*;
use sake_winapi::args::Hmenu;
use sake_winapi::guest::Va;

use super::{get_menu_info, set_menu_info};
use crate::menu::{Menu, Menus};
use crate::testing::{editing, memory_at};
use crate::windowmenu::WindowMenus;

const AT: u32 = 0x0001_0000;
/// MIM_MAXHEIGHT。
const MAX_HEIGHT: u32 = 1;

proptest! {
    /// 替えた高さの上限は読み返せる。cbSize が違えば FALSE で、書き換えない。
    #[test]
    fn menu_info_round_trips(height in any::<u32>(), size in prop_oneof![Just(28u32), 0u32..64]) {
        let mut menus = Menus::default();
        let bars = WindowMenus::default();
        let Some(menu) = menus.insert(Menu::default()).map(|menu| Hmenu(menu.get())) else { return Ok(()) };
        let mut memory = memory_at(AT, &[size, MAX_HEIGHT, 0, height, 0, 0, 0]);
        let expected = u32::from(size == 28);
        let set = set_menu_info(editing(&mut menus, &bars, &mut memory), (menu, Va::new(AT)));
        prop_assert_eq!(set.ok().map(|answer| answer.value), Some(expected));
        let mut read = memory_at(AT, &[28, MAX_HEIGHT]);
        let got = get_menu_info(editing(&mut menus, &bars, &mut read), (menu, Va::new(AT)));
        prop_assert_eq!(got.ok().map(|answer| answer.value), Some(1));
        let word = u32::from_le_bytes([12u32, 13, 14, 15].map(|at| read.get(&AT.wrapping_add(at)).copied().unwrap_or(0)));
        prop_assert_eq!(word, if size == 28 { height } else { 0 });
    }
}
