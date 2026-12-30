//! 旗で項目を足して替える関数の性質。

use proptest::prelude::*;
use sake_winapi::args::{Flags, Hmenu, MenuItem};
use sake_winapi::guest::Va;
use sake_winapi::portable::PointerId;
use sake_winapi::step::{Answer, Halt};

use super::{append_menu_a, append_menu_w, insert_menu_a, insert_menu_w, modify_menu_a, modify_menu_w};
use crate::menu::calls::Editing;
use crate::menu::{MF_BYPOSITION, Menu, Menus};
use crate::testing::{editing, memory_at};
use crate::windowmenu::WindowMenus;

const AT: u32 = 0x0001_0000;

type Append = for<'a> fn(Editing<'a>, (Hmenu, Flags, PointerId, Va)) -> Result<Answer, Halt>;
type At3 = for<'a> fn(Editing<'a>, (Hmenu, MenuItem, Flags, PointerId, Va)) -> Result<Answer, Halt>;
type Pick = (Append, At3, At3);

fn value(answer: Result<Answer, Halt>) -> Option<u32> {
    answer.ok().map(|answer| answer.value)
}

proptest! {
    /// 足した項目は番号で並び、差し込みは位置の前に入り、書き換えは番号を替える。無いメニューは FALSE。
    #[test]
    fn flagged_items_are_added_and_changed(first in 1u32..100, second in 100u32..200, third in 200u32..300, wide in any::<bool>()) {
        let mut menus = Menus::default();
        let bars = WindowMenus::default();
        let Some(menu) = menus.insert(Menu::default()).map(|menu| Hmenu(menu.get())) else { return Ok(()) };
        // 空の名前 (A の 1 バイトと W の 2 バイトの 0)。
        let mut memory = memory_at(AT, &[0]);
        let (append, insert, modify): Pick = if wide { (append_menu_w, insert_menu_w, modify_menu_w) } else { (append_menu_a, insert_menu_a, modify_menu_a) };
        let name = Va::new(AT);
        prop_assert_eq!(value(append(editing(&mut menus, &bars, &mut memory), (menu, Flags(0), PointerId(first), name))), Some(1));
        prop_assert_eq!(value(insert(editing(&mut menus, &bars, &mut memory), (menu, MenuItem(0), Flags(MF_BYPOSITION), PointerId(second), name))), Some(1));
        prop_assert_eq!(value(modify(editing(&mut menus, &bars, &mut memory), (menu, MenuItem(first), Flags(0), PointerId(third), name))), Some(1));
        let ids: Vec<Option<u32>> = (0..2).map(|at| menus.item(menu.0, at).map(|item| item.id)).collect();
        prop_assert_eq!(ids, vec![Some(second), Some(third)]);
        prop_assert_eq!(value(append(editing(&mut menus, &bars, &mut memory), (Hmenu(1), Flags(0), PointerId(first), name))), Some(0));
    }
}
