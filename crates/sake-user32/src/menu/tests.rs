use core::num::NonZeroU32;
use super::edit::{Ending, ending_of};

use super::marks::radio_items;
use sake_user32_core::menu::system::MadeSystemMenu;
use super::{Item, Menu, Menus};
use crate::cases::User32Case;
use sake_gdi32::windowed::WindowSurfaces;
use crate::seat::tests::{rect, window};
use crate::{Family, Hwnd, User};

/// 番号 `id` の、名前の無い項目。
fn plain(id: u32) -> Item {
    Item { id, ..Item::default() }
}

/// 番号 `id` の、サブメニュー `sub` の項目。
fn popup(id: u32, sub: u32) -> Item {
    Item { sub: Some(sub), ..plain(id) }
}

/// DestroyMenu は、ウィンドウのシステムメニューと、番号の有る無しによらず他のメニューのサブメニューを拒み、つないでいないメニューを通す。
#[test]
fn destroying_a_system_menu_or_a_submenu_is_refused() {
    let mut user = User::new(sake::run::Screen::default());
    let mut insert = |items| user.menus.insert(Menu { items, ..Menu::default() }).map_or(0, NonZeroU32::get);
    let (first, linked, system) = (insert(Vec::new()), insert(Vec::new()), insert(Vec::new()));
    let holder = insert(vec![popup(first, first), popup(7, linked)]);
    user.open(&mut WindowSurfaces::new(sake::run::Screen::Xga), Hwnd(2), window(rect(0, 0, 10, 10), 0, Family::Top, Vec::new()), crate::Role::Guest.into());
    let made = NonZeroU32::new(system).map(|menu| MadeSystemMenu { menu, bar: menu });
    user.menus.give_system(Hwnd(2), made.unwrap_or_else(|| panic!("メニューを作れない")));
    assert!([first, linked, system, holder].iter().all(|&menu| user.menus.get(menu).is_some()));
    assert_eq!(ending_of(&user, system), Err(User32Case::DestroySystemMenu));
    assert_eq!([first, linked].map(|menu| ending_of(&user, menu)), [Err(User32Case::DestroySubmenu); 2]);
    assert_eq!(ending_of(&user, holder), Ok(Ending::Gone));
    assert_eq!(user.bars.put(Hwnd(2), Some(holder)), None);
    assert_eq!(ending_of(&user, holder), Ok(Ending::KeepsRow));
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
    let owned = |first, last| radio_items(&menus, top, (first, last), false);
    assert_eq!(owned(60, 63), [(60, deep, 0), (62, deep, 1)]);
    assert_eq!(owned(61, u32::MAX), [(61, top, 0), (63, top, 2), (100, top, 1)]);
    assert_eq!(owned(62, 62), [(62, deep, 1)]);
    assert_eq!(owned(64, 99), []);
}
