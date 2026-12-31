//! 窓と部品。セルの旗 (`NSCellFlags`) の決まったビットは AppKit のセルの状態。

use super::{Path, Unread, name};
use crate::frame::rect;
use crate::interface::{Kind, Style, View, Window};
use crate::value::Node;
use crate::archive::Reference;

/// `NSCellFlags` のビット。
const STATE: i64 = 1 << 31;
const DISABLED: i64 = 1 << 29;
const EDITABLE: i64 = 1 << 28;
const BORDERED: i64 = 1 << 23;
const BEZELED: i64 = 1 << 22;
const SELECTABLE: i64 = 1 << 21;

fn flags(cell: Node<'_>) -> Result<i64, Unread> {
    match cell.integer(b"NSCellFlags")? {
        Some(flags) => Ok(flags),
        None => Err(Unread::Field("NSCellFlags".to_owned())),
    }
}

fn button(cell: Node<'_>) -> Result<Kind, Unread> {
    let title = cell.string(b"NSContents")?;
    let style = match cell.child(b"NSAlternateImage")? {
        Some(image) if image.class() == b"NSButtonImageSource" => match image.string(b"NSImageName")?.as_str() {
            "NSSwitch" => Style::Check,
            "NSRadioButton" => Style::Radio,
            _ => return Err(Unread::Field("NSImageName".to_owned())),
        },
        Some(image) => return Err(Unread::Class(name(image))),
        None => Style::Push,
    };
    let bezel = match cell.integer(b"NSBezelStyle")? {
        Some(bezel) => match u64::try_from(bezel) {
            Ok(bezel) => bezel,
            Err(_) => return Err(Unread::Field("NSBezelStyle".to_owned())),
        },
        None => 0,
    };
    Ok(Kind::Button { title, style, on: flags(cell)? & STATE != 0, bezel })
}

fn text_field(cell: Node<'_>) -> Result<Kind, Unread> {
    let flags = flags(cell)?;
    Ok(Kind::TextField {
        text: cell.string(b"NSContents")?,
        editable: flags & EDITABLE != 0,
        selectable: flags & (SELECTABLE | EDITABLE) != 0,
        bordered: flags & BORDERED != 0,
        bezeled: flags & BEZELED != 0,
        background: matches!(cell.boolean(b"NSDrawsBackground")?, Some(true)),
    })
}

fn view(node: Node<'_>, path: &mut Path) -> Result<View, Unread> {
    path.enter(node.id)?;
    let (kind, enabled) = match node.class() {
        b"NSView" => (Kind::Plain, true),
        class @ (b"NSButton" | b"NSTextField") => {
            let cell = node.required(b"NSCell")?;
            let kind = if class == b"NSButton" { button(cell)? } else { text_field(cell)? };
            (kind, flags(cell)? & DISABLED == 0)
        }
        _ => return Err(Unread::Class(name(node))),
    };
    let frame = match node.child(b"NSFrame")? {
        Some(frame) => rect(&frame.text()?)?,
        None => rect(&node.required(b"NSFrameSize")?.text()?)?,
    };
    let mut children = Vec::new();
    for child in node.list(b"NSSubviews")? {
        children.push(view(child, path)?);
    }
    path.leave();
    Ok(View { id: node.id, kind, frame, enabled, children })
}

pub(super) fn window(node: Node<'_>, visible: &[Reference]) -> Result<Window, Unread> {
    let Some(style) = node.integer(b"NSWindowStyleMask")? else {
        return Err(Unread::Field("NSWindowStyleMask".to_owned()));
    };
    let Ok(style) = u64::try_from(style) else {
        return Err(Unread::Field("NSWindowStyleMask".to_owned()));
    };
    Ok(Window {
        id: node.id,
        class: node.string(b"NSWindowClass")?,
        title: node.string(b"NSWindowTitle")?,
        style,
        content_rect: rect(&node.required(b"NSWindowRect")?.text()?)?,
        visible: visible.contains(&node.id),
        content: view(node.required(b"NSWindowView")?, &mut Path::default())?,
    })
}
