//! 項目の名前を読む関数の性質。

use proptest::prelude::*;
use sake_winapi::args::{DataLength, Flags, Hmenu, MenuItem};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{get_menu_string_a, get_menu_string_w};
use crate::menu::calls::Editing;
use crate::menu::{Item, Menu, Menus};
use crate::testing::{editing, memory_at};
use crate::windowmenu::WindowMenus;

type Call = for<'a> fn(Editing<'a>, (Hmenu, MenuItem, Va, DataLength, Flags)) -> Result<Answer, Halt>;

const AT: u32 = 0x0001_0000;

proptest! {
    /// 大きさ -1 まで写して写した数を返し、大きさ 0 は長さを返す。無い項目は 0。
    #[test]
    fn names_are_read_into_the_buffer(size in 0u32..8, wide in any::<bool>()) {
        let mut menus = Menus::default();
        let bars = WindowMenus::default();
        let item = Item { id: 7, text: Some("Name".encode_utf16().collect()), ..Item::default() };
        let Some(menu) = menus.insert(Menu { items: vec![item], ..Menu::default() }).map(|menu| Hmenu(menu.get())) else { return Ok(()) };
        let mut memory = memory_at(AT, &[]);
        let get: Call = if wide { get_menu_string_w } else { get_menu_string_a };
        let count = if size == 0 { 4 } else { size.saturating_sub(1).min(4) };
        let answer = get(editing(&mut menus, &bars, &mut memory), (menu, MenuItem(7), Va::new(AT), DataLength(size), Flags(0)));
        prop_assert_eq!(answer.ok().map(|answer| answer.value), Some(count));
        let first = if size == 0 { 0xAA } else if count == 0 { 0 } else { b'N' };
        prop_assert_eq!(memory.get(&AT).copied(), Some(first));
        let missing = get(editing(&mut menus, &bars, &mut memory), (menu, MenuItem(8), Va::new(AT), DataLength(size), Flags(0)));
        prop_assert_eq!(missing.ok().map(|answer| answer.value), Some(0));
    }
}
