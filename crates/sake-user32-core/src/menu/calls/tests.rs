//! メニューの表だけを見る関数と表の性質。

use core::num::NonZeroU32;

use proptest::prelude::*;
use sake_winapi::args::{Bool32, Flags, Hbitmap, Hmenu, Hwnd, MenuItem};
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;
use sake_winapi::word::{FALSE, TRUE};

use super::{MISSING, Menuing};
use crate::menu::item::{Item, MFS_CHECKED, MFS_DISABLED, MFS_GRAYED};
use crate::cases::User32Case;
use crate::menu::radio::{Member, Range};
use crate::menu::system::insert_system_menu;
use crate::menu::{At, MF_BYPOSITION, Menu, Menus};
use crate::windowmenu::WindowMenus;

/// 番号 `id` の、名前の無い項目。
fn plain(id: u32) -> Item {
    Item { id, ..Item::default() }
}

/// 番号 `id` の、サブメニュー `sub` の項目。
fn popup(id: u32, sub: u32) -> Item {
    Item { sub: Some(sub), ..plain(id) }
}

/// 項目の数が `count` で、番号が 100 からのメニューと、その後ろにサブメニューの項目一つ。
struct Sample {
    menus: Menus,
    bars: WindowMenus,
    top: u32,
    sub: u32,
    count: u32,
}

impl Sample {
    fn new(count: u32) -> Option<Self> {
        let mut menus = Menus::default();
        let sub = menus.insert(Menu { items: vec![plain(200)], ..Menu::default() })?.get();
        let mut items: Vec<Item> = (0..count).map(|key| plain(100u32.wrapping_add(key))).collect();
        items.push(Item { sub: Some(sub), ..plain(sub) });
        let top = menus.insert(Menu { items, ..Menu::default() })?.get();
        Some(Self { menus, bars: WindowMenus::default(), top, sub, count })
    }

    fn state(&mut self) -> Menuing<'_> {
        Menuing { menus: &mut self.menus, bars: &self.bars }
    }
}

proptest! {
    /// どの関数も、表の項目のとおりに答え、メニューでないハンドルは ERROR_INVALID_MENU_HANDLE、無い項目は -1 を返す。
    #[test]
    fn the_menu_functions_agree_with_the_table(count in 1u32..6, position in 0u32..8, flags in prop::sample::select(vec![0, MFS_CHECKED, MFS_GRAYED, MFS_DISABLED])) {
        let Some(mut sample) = Sample::new(count) else { return Ok(()) };
        let (top, sub, total) = (Hmenu(sample.top), Hmenu(sample.sub), sample.count.wrapping_add(1));
        let by_position = Flags(MF_BYPOSITION);
        let present = position < sample.count;
        let answered = |value| Ok(Answer::new(value));
        let no_menu = |value| Ok(Answer::fail(WinError::INVALID_MENU_HANDLE, value));

        let at = sample.menus.locate(top.0, At::flagged(position, by_position));
        prop_assert_eq!(at, (position < total).then(|| (top.0, sake_num::host_len(position))));
        let numbered = sample.menus.locate(top.0, At::flagged(100u32.wrapping_add(position), Flags(0)));
        prop_assert_eq!(numbered, present.then(|| (top.0, sake_num::host_len(position))));
        let members = sample.menus.radio_items(top.0, Range { first: position, last: u32::MAX, by_position: true });
        let want: Vec<Member> = (position..total).map(|key| Member { key, owner: top.0, index: sake_num::host_len(key) }).collect();
        prop_assert_eq!(members, want);

        prop_assert_eq!(super::get_menu_item_count(sample.state(), (top,)), answered(total));
        prop_assert_eq!(super::get_menu_item_count(sample.state(), (Hmenu(0),)), no_menu(MISSING));
        let submenu = if position == sample.count { sub.0 } else { 0 };
        prop_assert_eq!(super::get_sub_menu(sample.state(), (top, MenuItem(position))), answered(submenu));
        let id = if present {
            answered(100u32.wrapping_add(position))
        } else if position < total {
            answered(MISSING)
        } else {
            Ok(Answer::fail(WinError::INVALID_PARAMETER, MISSING))
        };
        prop_assert_eq!(super::get_menu_item_id(sample.state(), (top, MenuItem(position))), id);

        let target = (top, MenuItem(position), Flags(MF_BYPOSITION | flags));
        let before = if position < total { 0 } else { MISSING };
        let checked = super::check_menu_item(sample.state(), target);
        prop_assert_eq!(checked, answered(before));
        let enabled = super::enable_menu_item(sample.state(), target);
        prop_assert_eq!(enabled, answered(before));
        let stored = sample.menus.item(top.0, sake_num::host_len(position)).map(|item| item.state.bits() & (MFS_CHECKED | MFS_GRAYED | MFS_DISABLED));
        prop_assert_eq!(stored, (position < total).then_some(flags));
        if present {
            prop_assert_eq!(super::get_menu_state(sample.state(), (top, MenuItem(position), by_position)), answered(flags));
        }

        let chosen = super::set_menu_default_item(sample.state(), (top, MenuItem(position), Bool32(TRUE)));
        prop_assert_eq!(chosen.map(|answer| answer.value == TRUE), Ok(position < total));
        if present && flags & (MFS_GRAYED | MFS_DISABLED) == 0 {
            prop_assert_eq!(super::get_menu_default_item(sample.state(), (top, Bool32(TRUE), Flags(0))), answered(position));
        }

        let range = (top, MenuItem(0), MenuItem(sample.count.wrapping_sub(1)), MenuItem(position), by_position);
        let radio = super::check_menu_radio_item(sample.state(), range);
        prop_assert_eq!(radio, answered(u32::from(present)));
        let marked: Vec<bool> = (0..sample.count).filter_map(|key| sample.menus.item(top.0, sake_num::host_len(key))).map(|item| item.state.bits() & MFS_CHECKED != 0).collect();
        prop_assert_eq!(marked, (0..sample.count).map(|key| key == position).collect::<Vec<_>>());

        let pictures = (top, MenuItem(position), by_position, Hbitmap(1), Hbitmap(2));
        let set = super::set_menu_item_bitmaps(sample.state(), pictures);
        let want = if position < total { Answer::new(TRUE) } else { Answer::fail(WinError::MENU_ITEM_NOT_FOUND, FALSE) };
        prop_assert_eq!(set, Ok(want));
        prop_assert_eq!(super::is_menu(sample.state(), (top,)), answered(TRUE));
        prop_assert_eq!(super::get_menu_check_mark_dimensions(sample.state(), ()), answered(15 << 16 | 15));

        let made = super::create_menu(sample.state(), ());
        let made = made.map(|answer| Hmenu(answer.value));
        prop_assert!(made.as_ref().is_ok_and(|&menu| sample.menus.get(menu.0).is_some_and(|found| found.items.is_empty())));
        prop_assert!(super::destroy_menu(sample.state(), (sub,)).is_err(), "サブメニューは壊さない");
        let replaced = sample.bars.put(Hwnd(1), Some(top.0));
        prop_assert_eq!(replaced, None);
        let marking = super::check_menu_item(sample.state(), (top, MenuItem(0), by_position));
        prop_assert!(marking.is_err(), "ウィンドウのメニューの行の印は変えない");
        prop_assert_eq!(super::destroy_menu(sample.state(), (top,)), answered(TRUE));
        prop_assert_eq!(super::is_menu(sample.state(), (top,)), no_menu(FALSE));
        prop_assert_eq!(super::is_menu(sample.state(), (sub,)), no_menu(FALSE));
    }
}

/// システムメニューと、他のメニューのサブメニューは壊さず、表も変えない。
#[test]
fn destroying_a_system_menu_or_a_submenu_is_refused() {
    let Some(mut sample) = Sample::new(1) else { panic!("メニューを作れない") };
    let made = insert_system_menu(&mut sample.menus);
    let Some(made) = made else { panic!("システムメニューを作れない") };
    sample.menus.give_system(Hwnd(2), made);
    for (menu, case) in [(made.menu.get(), User32Case::DestroySystemMenu), (sample.sub, User32Case::DestroySubmenu)] {
        assert_eq!(super::destroy_menu(sample.state(), (Hmenu(menu),)), Err(super::refused(case)));
        assert!(sample.menus.get(menu).is_some());
    }
}

/// 番号の範囲の項目は、在る番号のうち最も小さいものを持つメニューの中だけ。同じ番号の二つ目の項目と、他のメニューの項目は含まない (Windows 実機
/// guest/menuradio.golden の twin・owner)。
#[test]
fn radio_ranges_stay_in_the_menu_of_the_lowest_id() {
    let mut menus = Menus::default();
    let mut insert = |items| menus.insert(Menu { items, ..Menu::default() }).map_or(0, NonZeroU32::get);
    let deep = insert(vec![plain(60), plain(62)]);
    let top = insert(vec![plain(61), popup(100, deep), plain(63), plain(61)]);
    assert_eq!(menus.ids(top).into_iter().collect::<Vec<_>>(), [60, 61, 62, 63, 100]);
    let owned = |first, last| menus.radio_items(top, Range { first, last, by_position: false }).into_iter().map(|member| (member.key, member.owner, member.index)).collect::<Vec<_>>();
    assert_eq!(owned(60, 63), [(60, deep, 0), (62, deep, 1)]);
    assert_eq!(owned(61, u32::MAX), [(61, top, 0), (63, top, 2), (100, top, 1)]);
    assert_eq!(owned(62, 62), [(62, deep, 1)]);
    assert_eq!(owned(64, 99), []);
}
