//! メニューの行と、開いた一覧の、画面の木。

use sake_num::{Absent, OrAbsent as _};
use sake_scene::{BarEntry, Element, Id, Kind as Role, MenuEntry, Reach, Text};

use crate::appkit::menus::{Item, Menus};

/// 下の一覧の深さの上限。
const DEPTH: u32 = 16;

/// メニュー `menu` の項目。
fn entries(menus: &Menus, menu: u64, depth: u32) -> Vec<MenuEntry> {
    let mut listed = Vec::new();
    for at in menus.menus.get(&menu).into_iter().flat_map(|menu| &menu.items) {
        if let Some(item) = menus.items.get(at) {
            listed.push(entry(menus, item, depth));
        }
    }
    listed
}

/// 項目の題。下の一覧のある項目は、その一覧の題が出る。
fn title<'a>(menus: &'a Menus, item: &'a Item) -> &'a [u16] {
    let below = item.submenu.and_then(|menu| menus.menus.get(&menu)).map(|menu| menu.title.as_slice()).filter(|title| !title.is_empty());
    below.absent(Absent::NotFound, &item.title)
}

fn entry(menus: &Menus, item: &Item, depth: u32) -> MenuEntry {
    if item.separator {
        return MenuEntry::Separator;
    }
    let items = match item.submenu {
        Some(below) if depth < DEPTH => entries(menus, below, depth.wrapping_add(1)),
        Some(_) | None => Vec::new(),
    };
    MenuEntry::Item { name: Text::new(title(menus, item)), shortcut: None, command: Some(item.serial), checked: false, disabled: !item.usable, items }
}

/// アプリのメニューの行。
pub(super) fn bar(menus: &Menus) -> Vec<BarEntry> {
    let mut entries = entries(menus, menus.main, 0);
    // (行の初めの項目は、アプリの名前で出る)
    if let Some(MenuEntry::Item { name, .. }) = entries.first_mut() {
        *name = Text::new(&menus.application);
    }
    let mut bar = Vec::new();
    for entry in entries {
        if entry != MenuEntry::Separator {
            bar.push(BarEntry { entry, reach: Reach::Press });
        }
    }
    bar
}

/// 開いた一覧の項目。
fn listed(menus: &Menus, item: &Item) -> Element {
    Element {
        id: Id(item.serial),
        kind: Role::MenuItem { checked: false, submenu: item.submenu.is_some(), selected: false },
        name: Text::new(title(menus, item)),
        reach: if item.usable { Reach::Press } else { Reach::Disabled },
        focused: false,
        menu: Vec::new(),
        children: Vec::new(),
    }
}

/// 開いた一覧のうち一番下のもの。区切りは並べない。
pub(super) fn opened(menus: &Menus) -> Option<Element> {
    let at = *menus.open.last()?;
    let menu = menus.menus.get(&at)?;
    let mut children = Vec::new();
    for item in menu.items.iter().filter_map(|at| menus.items.get(at)) {
        if !item.separator {
            children.push(listed(menus, item));
        }
    }
    // (一覧の番号は、開いた項目の番号)
    let opener = menus.items.values().find(|item| item.submenu == Some(at)).map(|item| item.serial);
    Some(Element { id: Id(opener.absent(Absent::NotFound, 0)), kind: Role::UndrawnMenu, name: Text::new(&menu.title), reach: Reach::Inert, focused: false, menu: Vec::new(), children })
}
