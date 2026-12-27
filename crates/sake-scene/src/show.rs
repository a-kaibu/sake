//! 木の文字の形。一行に一つの部品で、字下げが入れ子。

use core::fmt::{self, Write as _};

use super::{Check, Element, Id, Kind, MenuEntry, Reach, Scene};

fn indent(out: &mut fmt::Formatter<'_>, depth: usize) -> fmt::Result {
    (0..depth).try_for_each(|_| out.write_str("  "))
}

fn entry(out: &mut fmt::Formatter<'_>, depth: usize, menu: &MenuEntry) -> fmt::Result {
    indent(out, depth)?;
    let MenuEntry::Item { name, shortcut, command, checked, disabled, items } = menu else {
        return out.write_str("separator\n");
    };
    write!(out, "menuitem {name}")?;
    if let Some(shortcut) = shortcut {
        write!(out, " key={shortcut}")?;
    }
    if let Some(command) = command {
        write!(out, " command={command}")?;
    }
    if *checked {
        out.write_str(" [checked]")?;
    }
    if *disabled {
        out.write_str(" [disabled]")?;
    }
    out.write_char('\n')?;
    items.iter().try_for_each(|item| entry(out, depth.saturating_add(1), item))
}

fn element(out: &mut fmt::Formatter<'_>, depth: usize, part: &Element) -> fmt::Result {
    indent(out, depth)?;
    let Element { id: Id(id), kind, name, reach, focused, menu, children } = part;
    write!(out, "{} {name}", kind.name())?;
    // 描いた文字は部品でないので、描いたウィンドウのハンドルは書かない (`#番号` はウィンドウを名指す)。
    if !matches!(kind, Kind::Drawn) {
        write!(out, " #{id}")?;
    }
    match kind {
        Kind::Edit { value: Some(value) } | Kind::ComboBox { value } => write!(out, " value={value}")?,
        Kind::Edit { value: None } => out.write_str(" [password]")?,
        Kind::Progress { low, high, position: Some(position) } => write!(out, " value={} range={}..{}", position.bare(), low.bare(), high.bare())?,
        Kind::Progress { low, high, position: None } => write!(out, " range={}..{}", low.bare(), high.bare())?,
        Kind::Slider { value, low, high } => write!(out, " value={} range={}..{}", value.bare(), low.bare(), high.bare())?,
        Kind::CheckBox { check: Check::On } | Kind::RadioButton { check: Check::On } | Kind::Switch { check: Check::On } => out.write_str(" [checked]")?,
        Kind::CheckBox { check: Check::Mixed } | Kind::RadioButton { check: Check::Mixed } | Kind::Switch { check: Check::Mixed } => out.write_str(" [mixed]")?,
        Kind::Button { default: true } => out.write_str(" [default]")?,
        Kind::UndrawnMenu => out.write_str(" [not drawn]")?,
        Kind::MenuItem { checked, submenu, selected } => {
            if *checked {
                out.write_str(" [checked]")?;
            }
            if *submenu {
                out.write_str(" [submenu]")?;
            }
            if *selected {
                out.write_str(" [selected]")?;
            }
        }
        Kind::ListItem { selected: true } | Kind::TabItem { selected: true } => out.write_str(" [selected]")?,
        Kind::ListBox
        | Kind::ListItem { selected: false }
        | Kind::Tab
        | Kind::TabItem { selected: false }
        | Kind::Window
        | Kind::Pane
        | Kind::Dialog
        | Kind::Button { default: false }
        | Kind::CheckBox { check: Check::Off }
        | Kind::RadioButton { check: Check::Off }
        | Kind::Switch { check: Check::Off }
        | Kind::Group
        | Kind::Label
        | Kind::Drawn
        | Kind::Image
        | Kind::Line
        | Kind::Video
        | Kind::Opaque(_) => {}
    }
    if *focused {
        out.write_str(" [focused]")?;
    }
    match reach {
        Reach::Covered => out.write_str(" [covered]")?,
        Reach::OffScreen => out.write_str(" [offscreen]")?,
        Reach::Disabled => out.write_str(" [disabled]")?,
        Reach::At(_) | Reach::Press | Reach::Inert => {}
    }
    out.write_char('\n')?;
    if !menu.is_empty() {
        indent(out, depth.saturating_add(1))?;
        out.write_str("menu\n")?;
        menu.iter().try_for_each(|item| entry(out, depth.saturating_add(2), &item.entry))?;
    }
    children.iter().try_for_each(|child| element(out, depth.saturating_add(1), child))
}

impl fmt::Display for Scene {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.windows.iter().try_for_each(|window| element(out, 0, window))
    }
}
