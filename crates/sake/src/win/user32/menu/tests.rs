use core::num::NonZeroU32;
use super::edit::{Ending, ending_of};
use super::{Bar, Item, Menu, Menus, Target, WindowMenu};
use crate::win::cases::User32Case;
use crate::win::user32::shared::tests::{rect, window};
use crate::win::user32::{Family, Hwnd, User, Window};

/// 行き先 `target` の、名前の無い項目。
const fn item(target: Target) -> Item {
    Item { checked: false, grayed: false, disabled: false, target, text: Vec::new(), picture: false, data: 0, radio: false, measured: false }
}

/// GetMenuItemRect が忘れた行を並べ直す旗は、全ての項目を計り、並べ、活性の色の行の 0x800 だけ (Windows 実機
/// guest/killmenu.golden)。測っていない行 (計っていない項目がある、並べていない、非活性の色) は並べ直さずに拒む。
#[test]
fn only_a_measured_active_laid_out_bar_is_relaid() {
    let item = |measured| Item { measured, ..item(Target::Command(1)) };
    for laid_out in [false, true] {
        for inactive in [false, true] {
            for measured in [[false, false], [true, false], [false, true], [true, true]] {
                let menu = Menu { items: measured.iter().map(|&m| item(m)).collect(), bar: Bar { laid_out, inactive } };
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
    let popup = |sub| Menu { items: vec![item(Target::Popup(sub))], ..Menu::default() };
    let handles = [Some(Menu::default()), None, None].into_iter().fold(Vec::new(), |mut made: Vec<u32>, menu: Option<Menu>| {
        let menu = menu.unwrap_or_else(|| popup(made.last().copied().unwrap_or(0)));
        made.extend(menus.insert(menu).map(NonZeroU32::get));
        made
    });
    let [low, middle, top] = handles[..] else { panic!("{handles:?}") };
    for (from, reached) in [(low, [true, false, false]), (middle, [true, true, false]), (top, [true, true, true])] {
        assert_eq!([low, middle, top].map(|to| menus.reaches(from, to)), reached, "{from:#x}");
    }
}

/// DestroyMenu は、ウィンドウのシステムメニューと、番号の有る無しによらず他のメニューのサブメニューを拒み、つないでいないメニューを通す。
#[test]
fn destroying_a_system_menu_or_a_submenu_is_refused() {
    let mut user = User::new(crate::run::Screen::default());
    let mut insert = |items| user.menus.insert(Menu { items, ..Menu::default() }).map_or(0, NonZeroU32::get);
    let (popup, linked, system) = (insert(Vec::new()), insert(Vec::new()), insert(Vec::new()));
    let holder = insert(vec![item(Target::Popup(popup)), item(Target::Linked { id: 7, sub: linked, separator: false })]);
    user.windows.insert(Hwnd(2), Window { system_menu: NonZeroU32::new(system), ..window(rect(0, 0, 10, 10), 0, Family::Top, Vec::new()) });
    assert!([popup, linked, system, holder].iter().all(|&menu| user.menus.get(menu).is_some()));
    assert_eq!(ending_of(&user, system), Err(User32Case::DestroySystemMenu));
    assert_eq!([popup, linked].map(|menu| ending_of(&user, menu)), [Err(User32Case::DestroySubmenu); 2]);
    assert_eq!(ending_of(&user, holder), Ok(Ending::Gone));
    if let Some(window) = user.windows.get_mut(&Hwnd(2)) {
        window.menu = Some(WindowMenu { handle: holder, items: Box::default() });
    }
    assert_eq!(ending_of(&user, holder), Ok(Ending::KeepsRow));
}

/// ウィンドウのメニューを壊すと、メニューとサブメニューのハンドルは無効になるが、最上段の項目は外すまで行に残る。
#[test]
fn a_destroyed_bar_keeps_its_row_until_released() {
    let mut menus = Menus::default();
    let popup = menus.insert(Menu { items: vec![item(Target::Command(3))], ..Menu::default() }).map_or(0, NonZeroU32::get);
    let row = Menu { items: vec![item(Target::Popup(popup)), item(Target::Command(5))], ..Menu::default() };
    let bar = menus.insert(row.clone()).map_or(0, NonZeroU32::get);
    assert_eq!((menus.get(bar), menus.bar(bar)), (Some(&row), Some(&row)));
    menus.release(bar);
    assert_eq!(menus.get(bar), Some(&row));
    menus.destroy_attached(bar);
    assert_eq!((menus.get(bar), menus.get(popup), menus.bar(bar)), (None, None, Some(&row)));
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
    let low = insert(vec![item(Target::Command(1))]);
    let top = insert(vec![item(Target::Popup(low))]);
    let free = insert(Vec::new());
    let before = menus.get(low).cloned();
    for sub in [low, top] {
        let targets = [Target::Popup(sub), Target::Linked { id: 7, sub, separator: false }];
        for target in targets {
            assert_eq!(menus.insert_item(low, 0, item(target)), Err(User32Case::SubmenuInsideItself));
            assert_eq!(menus.replace_item(low, 0, item(target)), Err(User32Case::SubmenuInsideItself));
        }
        assert_eq!(menus.link_item(low, 0, Some(sub)), Err(User32Case::SubmenuInsideItself));
        assert_eq!(menus.get(low), before.as_ref());
    }
    assert_eq!(menus.link_item(low, 0, Some(free)), Ok(()));
    assert_eq!(menus.insert_item(free, 0, item(Target::Popup(top))), Err(User32Case::SubmenuInsideItself));
    assert_eq!(menus.insert_item(free, 0, item(Target::Command(2))), Ok(()));
}
