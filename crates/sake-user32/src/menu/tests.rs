use super::Target;
use core::num::NonZeroU32;
use super::edit::{Ending, ending_of};
use super::item::{Fields, Kind, Label, Marks};
use super::marks::radio_items;
use super::system::{MadeSystemMenu, insert_system_menu};
use super::{Bar, Item, Menu, Menus, WindowMenu};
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

/// GetMenuItemRect が忘れた行を並べ直す旗は、全ての項目を計り、並べ、活性の色の行の 0x800 だけ (Windows 実機
/// guest/killmenu.golden)。測っていない行 (計っていない項目がある、並べていない、非活性の色) は並べ直さずに拒む。
#[test]
fn only_a_measured_active_laid_out_bar_is_relaid() {
    let item = |measured| Item { measured, ..plain(1) };
    for laid_out in [false, true] {
        for inactive in [false, true] {
            for measured in [[false, false], [true, false], [false, true], [true, true]] {
                let menu = Menu { items: measured.iter().map(|&m| item(m)).collect(), bar: Bar { laid_out, inactive }, ..Menu::default() };
                let want = (laid_out && !inactive && measured == [true, true]).then_some(0x800);
                assert_eq!(menu.relaid_flags(), want, "laid_out={laid_out} inactive={inactive} measured={measured:?}");
            }
        }
    }
}

/// メニューは自分と、入れ子の下のメニューまでに着き、上のメニューには着かない (SetMenuItemInfoA が輪を作るつなぎを拒む根拠)。
#[test]
fn a_menu_reaches_itself_and_its_submenus() {
    let mut menus = Menus::default();
    let holder = |sub| Menu { items: vec![popup(sub, sub)], ..Menu::default() };
    let handles = [Some(Menu::default()), None, None].into_iter().fold(Vec::new(), |mut made: Vec<u32>, menu: Option<Menu>| {
        let menu = menu.unwrap_or_else(|| holder(made.last().copied().unwrap_or(0)));
        made.extend(menus.insert(menu).map(NonZeroU32::get));
        made
    });
    let [low, middle, top] = handles[..] else { panic!("{handles:?}") };
    for (from, reached) in [(low, [true, false, false]), (middle, [true, true, false]), (top, [true, true, true])] {
        assert_eq!([low, middle, top].map(|to| menus.reaches(from, Target(to))), reached, "{from:#x}");
    }
}

/// DestroyMenu は、ウィンドウのシステムメニューと、番号の有る無しによらず他のメニューのサブメニューを拒み、つないでいないメニューを通す。
#[test]
fn destroying_a_system_menu_or_a_submenu_is_refused() {
    let mut user = User::new(sake::run::Screen::default());
    let mut insert = |items| user.menus.insert(Menu { items, ..Menu::default() }).map_or(0, NonZeroU32::get);
    let (first, linked, system) = (insert(Vec::new()), insert(Vec::new()), insert(Vec::new()));
    let holder = insert(vec![popup(first, first), popup(7, linked)]);
    user.open(&mut WindowSurfaces::new(sake::run::Screen::Xga), Hwnd(2), window(rect(0, 0, 10, 10), 0, Family::Top, Vec::new()));
    let made = NonZeroU32::new(system).map(|menu| MadeSystemMenu { menu, bar: menu });
    user.menus.give_system(Hwnd(2), made.unwrap_or_else(|| panic!("メニューを作れない")));
    assert!([first, linked, system, holder].iter().all(|&menu| user.menus.get(menu).is_some()));
    assert_eq!(ending_of(&user, system), Err(User32Case::DestroySystemMenu));
    assert_eq!([first, linked].map(|menu| ending_of(&user, menu)), [Err(User32Case::DestroySubmenu); 2]);
    assert_eq!(ending_of(&user, holder), Ok(Ending::Gone));
    if let Some(window) = user.windows.get_mut(Hwnd(2)) {
        window.menu = Some(WindowMenu { handle: holder, items: Box::default() });
    }
    assert_eq!(ending_of(&user, holder), Ok(Ending::KeepsRow));
}

/// ウィンドウを壊すと、そのシステムメニューとそれを持つメニューだけが無くなり、他のウィンドウのものは残る。
#[test]
fn a_window_takes_its_system_menu_with_it() {
    let mut menus = Menus::default();
    let made = [2, 3].map(|number| {
        let made = insert_system_menu(&mut menus)?;
        menus.give_system(Hwnd(number), made);
        Some(made)
    });
    let [Some(gone), Some(left)] = made else { panic!("{made:?}") };
    let alive = |menus: &Menus| [gone.menu, gone.bar, left.menu, left.bar].map(|menu| menus.get(menu.get()).is_some());
    assert_eq!(alive(&menus), [true; 4]);
    menus.destroy_system(Hwnd(2));
    assert_eq!(alive(&menus), [false, false, true, true]);
    menus.destroy_system(Hwnd(4));
    assert_eq!(alive(&menus), [false, false, true, true], "作っていないウィンドウは何も壊さない");
}

/// ウィンドウのメニューを壊すと、メニューとサブメニューのハンドルは無効になるが、最上段の項目は外すまで行に残る。
#[test]
fn a_destroyed_bar_keeps_its_row_until_released() {
    let mut menus = Menus::default();
    let sub = menus.insert(Menu { items: vec![plain(3)], ..Menu::default() }).map_or(0, NonZeroU32::get);
    let row = Menu { items: vec![popup(sub, sub), plain(5)], ..Menu::default() };
    let bar = menus.insert(row.clone()).map_or(0, NonZeroU32::get);
    assert_eq!((menus.get(bar), menus.bar(bar)), (Some(&row), Some(&row)));
    menus.release(bar);
    assert_eq!(menus.get(bar), Some(&row));
    menus.destroy_attached(bar);
    assert_eq!((menus.get(bar), menus.get(sub), menus.bar(bar)), (None, None, Some(&row)));
    menus.release(bar);
    assert_eq!(menus.bar(bar), None);
    menus.destroy_attached(bar);
    assert_eq!(menus.bar(bar), None);
}

/// 項目をつなぐ操作 (足す・取り替える・つなぎ替える) はどれも、自分か、自分を中に持つメニューをサブメニューにする項目を拒んで何も変えない。他の
/// メニューならつなぐ。
#[test]
fn a_submenu_never_holds_itself() {
    let mut menus = Menus::default();
    let mut insert = |items| menus.insert(Menu { items, ..Menu::default() }).map_or(0, NonZeroU32::get);
    let low = insert(vec![plain(1)]);
    let top = insert(vec![popup(low, low)]);
    let free = insert(Vec::new());
    let before = menus.get(low).cloned();
    for sub in [low, top] {
        assert_eq!(menus.insert_item(low, 0, popup(7, sub)), Err(User32Case::SubmenuInsideItself));
        assert_eq!(menus.change_item(low, 0, Fields { sub: Some(sub), ..Fields::default() }), Err(User32Case::SubmenuInsideItself));
        assert_eq!(menus.get(low), before.as_ref());
    }
    assert_eq!(menus.change_item(low, 0, Fields { sub: Some(free), ..Fields::default() }), Ok(()));
    assert_eq!(menus.insert_item(free, 0, popup(top, top)), Err(User32Case::SubmenuInsideItself));
    assert_eq!(menus.insert_item(free, 0, plain(2)), Ok(()));
}

/// 名前を知らない項目は、欄を書き換えて作った項目には無い (名前もビットマップも無ければ区切りになる)。システムメニューの、区切りでない項目だけ。
#[test]
fn only_system_items_have_unknown_names() {
    let texts = [None, Some(None), Some(Some(Vec::new())), Some(Some(vec![0x61]))];
    for text in texts {
        for bitmap in [None, Some(0), Some(9)] {
            for kind in [0u32, 0x20, 0x100, 0x200, 0x800].into_iter().filter_map(Kind::of) {
                let item = Item::new(Fields { text: text.clone().map(Label::of), bitmap, kind: Some(kind), marks: Some(Marks::default()), ..Fields::default() });
                assert!(!item.unnamed(), "{item:?}");
            }
        }
    }
    let known = super::system::SYSTEM_ITEMS.map(|id| (id, super::system::system_item(id).unnamed()));
    assert!(known.iter().all(|&(id, unnamed)| unnamed == (id != 0)), "{known:x?}");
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
