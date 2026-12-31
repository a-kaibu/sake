//! 開くパネルと保存のパネルの一覧の、画面の木。

use sake_scene::{Element, Kind as Role, Reach};

use super::chooser::element;

use crate::appkit::views::Screen;

/// 窓 `window` がパネルなら、中身の部品の並び `children` の名前の欄の後に、一覧を入れる。
///
/// 一覧の名前は開いているディレクトリの名前で、ディレクトリの項目は名前の後に `/` を付ける。
pub(super) fn insert(screen: &Screen, window: u64, children: &mut Vec<Element>) {
    let Some(browser) = screen.browser.as_ref().filter(|browser| browser.parts.window == window) else { return };
    let items = browser
        .items
        .iter()
        .map(|item| {
            let slash = if item.entry.directory { "/" } else { "" };
            let name = format!("{}{slash}", String::from_utf8_lossy(&item.entry.name));
            element(item.serial, Role::ListItem { selected: item.picked }, &name, Reach::Press, Vec::new())
        })
        .collect();
    // (開いているディレクトリの名前は、道の最後の区切りの後)
    let mut name = Vec::new();
    let mut separated = false;
    for &byte in &browser.directory {
        if byte == b'/' {
            separated = true;
        } else {
            if separated {
                name.clear();
                separated = false;
            }
            name.push(byte);
        }
    }
    let folder = if name.is_empty() { "/".to_owned() } else { String::from_utf8_lossy(&name).into_owned() };
    let list = element(browser.list, Role::ListBox, &folder, Reach::Inert, items);
    let at = if browser.parts.naming.is_some() { 2 } else { 0 };
    children.insert(at.min(children.len()), list);
}
