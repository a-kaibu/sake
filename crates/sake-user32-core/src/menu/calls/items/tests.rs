//! MENUITEMINFO で項目を差し込む・書き換える・読む関数の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Bool32, Hmenu, MenuItem};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{get_menu_item_info_a, get_menu_item_info_w, insert_menu_item_a, insert_menu_item_w, set_menu_item_info_a, set_menu_item_info_w};
use crate::menu::calls::Editing;
use crate::menu::{Menu, Menus};
use crate::testing::{editing, memory_at};
use crate::windowmenu::WindowMenus;

const AT: u32 = 0x0001_0000;
const MIIM_ID: u32 = 0x0002;
const MIIM_DATA: u32 = 0x0020;

fn value(answer: Result<Answer, Halt>) -> Option<u32> {
    answer.ok().map(|answer| answer.value)
}

type Call = for<'a> fn(Editing<'a>, (Hmenu, MenuItem, Bool32, Va)) -> Result<Answer, Halt>;

fn word(memory: &BTreeMap<u32, u8>, offset: u32) -> u32 {
    u32::from_le_bytes([0, 1, 2, 3].map(|byte| memory.get(&AT.wrapping_add(offset).wrapping_add(byte)).copied().unwrap_or(0)))
}

proptest! {
    /// 差し込んだ番号とデータは読み返せ、書き換えはそれを替える。A と W の版は同じ。
    #[test]
    fn item_info_round_trips(id in any::<u32>(), data in any::<u32>(), next in any::<u32>(), wide in any::<bool>()) {
        let mut menus = Menus::default();
        let bars = WindowMenus::default();
        let Some(menu) = menus.insert(Menu::default()).map(|menu| Hmenu(menu.get())) else { return Ok(()) };
        // cbSize、fMask、fType、fState、wID、hSubMenu、hbmpChecked、hbmpUnchecked、dwItemData、dwTypeData、cch。
        let mut memory = memory_at(AT, &[44, MIIM_ID | MIIM_DATA, 0, 0, id, 0, 0, 0, data, 0, 0]);
        let (insert, set, get): (Call, Call, Call) = if wide {
            (insert_menu_item_w, set_menu_item_info_w, get_menu_item_info_w)
        } else {
            (insert_menu_item_a, set_menu_item_info_a, get_menu_item_info_a)
        };
        let args = (menu, MenuItem(0), Bool32(1), Va::new(AT));
        prop_assert_eq!(value(insert(editing(&mut menus, &bars, &mut memory), args)), Some(1));
        memory.insert(AT.wrapping_add(16), 0);
        prop_assert_eq!(value(get(editing(&mut menus, &bars, &mut memory), args)), Some(1));
        prop_assert_eq!((word(&memory, 16), word(&memory, 32)), (id, data));
        for (byte, at) in next.to_le_bytes().into_iter().zip(AT.wrapping_add(32)..) {
            memory.insert(at, byte);
        }
        prop_assert_eq!(value(set(editing(&mut menus, &bars, &mut memory), args)), Some(1));
        prop_assert_eq!(menus.item(menu.0, 0).map(|item| item.data), Some(next));
    }
}
