//! メニューと項目。アプリのメニューの帯は、名前が `_NSMainMenu`。

use super::{Path, Unread, name};
use crate::interface::{Menu, MenuItem};
use crate::value::Node;

fn item(node: Node<'_>, path: &mut Path) -> Result<MenuItem, Unread> {
    if node.class() != b"NSMenuItem" {
        return Err(Unread::Class(name(node)));
    }
    let modifiers = match node.integer(b"NSKeyEquivModMask")? {
        Some(mask) => match u64::try_from(mask) {
            Ok(mask) => mask,
            Err(_) => return Err(Unread::Field("NSKeyEquivModMask".to_owned())),
        },
        None => 0,
    };
    let separator = matches!(node.boolean(b"NSIsSeparator")?, Some(true));
    let disabled = matches!(node.boolean(b"NSIsDisabled")?, Some(true));
    let submenu = match node.child(b"NSSubmenu")? {
        Some(submenu) => Some(menu(submenu, path)?),
        None => None,
    };
    Ok(MenuItem {
        id: node.id,
        title: node.string(b"NSTitle")?,
        key: node.string(b"NSKeyEquiv")?,
        modifiers,
        separator,
        enabled: !disabled && !separator,
        submenu,
    })
}

pub(super) fn menu(node: Node<'_>, path: &mut Path) -> Result<Menu, Unread> {
    if node.class() != b"NSMenu" {
        return Err(Unread::Class(name(node)));
    }
    path.enter(node.id)?;
    let mut items = Vec::new();
    for child in node.list(b"NSMenuItems")? {
        items.push(item(child, path)?);
    }
    path.leave();
    Ok(Menu { id: node.id, title: node.string(b"NSTitle")?, main: node.string(b"NSName")? == "_NSMainMenu", items })
}
