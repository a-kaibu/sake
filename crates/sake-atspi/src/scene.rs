//! 読んだ部品の木を、エージェントの読む画面の木 ([`sake_scene`]) にする。
//!
//! X サーバーの画面の木の最上位のウィンドウは、部品の役割を持たない。アプリの最上位の部品と同じ題のウィンドウがあれば、
//! そのウィンドウの中身を部品の木に置き換える。

use sake_scene::{Check, Element, Id, Kind, Point, Reach, Scene, Text};

use super::Accessibility;
use super::tree::{Extents, Node, Presence, State, States};

/// AT-SPI の役割の番号ごとの名 (`atspi_role_get_name`)。
const ROLES: [&str; 130] = [
    "invalid", "accelerator label", "alert", "animation", "arrow", "calendar", "canvas", "check box", "check menu item", "color chooser",
    "column header", "combo box", "date editor", "desktop icon", "desktop frame", "dial", "dialog", "directory pane", "drawing area",
    "file chooser", "filler", "focus traversable", "font chooser", "frame", "glass pane", "html container", "icon", "image",
    "internal frame", "label", "layered pane", "list", "list item", "menu", "menu bar", "menu item", "option pane", "page tab",
    "page tab list", "panel", "password text", "popup menu", "progress bar", "push button", "radio button", "radio menu item",
    "root pane", "row header", "scroll bar", "scroll pane", "separator", "slider", "spin button", "split pane", "status bar", "table",
    "table cell", "table column header", "table row header", "tearoff menu item", "terminal", "text", "toggle button", "tool bar",
    "tool tip", "tree", "tree table", "unknown", "viewport", "window", "extended", "header", "footer", "paragraph", "ruler",
    "application", "autocomplete", "editbar", "embedded", "entry", "chart", "caption", "document frame", "heading", "page", "section",
    "redundant object", "form", "link", "input method window", "table row", "tree item", "document spreadsheet",
    "document presentation", "document text", "document web", "document email", "comment", "list box", "grouping", "image map",
    "notification", "info bar", "level bar", "title bar", "block quote", "audio", "video", "definition", "article", "landmark", "log",
    "marquee", "math", "rating", "timer", "static", "math fraction", "math root", "subscript", "superscript", "description list",
    "description term", "description value", "footnote", "content deletion", "content insertion", "mark", "suggestion",
    "push button menu",
];

fn text(of: &str) -> Text {
    let units: Vec<u16> = of.encode_utf16().collect();
    Text::new(&units)
}

const fn check(states: States) -> Check {
    if states.has(State::INDETERMINATE) {
        Check::Mixed
    } else if states.has(State::CHECKED) {
        Check::On
    } else {
        Check::Off
    }
}

fn kind(node: &Node) -> Kind {
    let states = node.states;
    let value = || node.text.as_deref().map(text);
    let Some(name) = usize::try_from(node.role).ok().and_then(|role| ROLES.get(role)) else { return Kind::Opaque("unknown") };
    match *name {
        "frame" | "window" => Kind::Window,
        "dialog" | "alert" | "file chooser" | "color chooser" | "font chooser" => Kind::Dialog,
        "panel" | "filler" => Kind::Pane,
        "grouping" => Kind::Group,
        "push button" => Kind::Button { default: states.has(State::DEFAULT) },
        "toggle button" => Kind::Switch { check: check(states) },
        "check box" => Kind::CheckBox { check: check(states) },
        "radio button" => Kind::RadioButton { check: check(states) },
        "text" | "entry" | "password text" if states.has(State::EDITABLE) => Kind::Edit { value: value() },
        "label" | "static" | "text" | "entry" => Kind::Label,
        "combo box" => Kind::ComboBox { value: text(&node.name) },
        "list" | "list box" => Kind::ListBox,
        "list item" => Kind::ListItem { selected: states.has(State::SELECTED) },
        "page tab list" => Kind::Tab,
        "page tab" => Kind::TabItem { selected: states.has(State::SELECTED) },
        "menu item" | "check menu item" | "radio menu item" => Kind::MenuItem { checked: states.has(State::CHECKED), submenu: false, selected: states.has(State::SELECTED) },
        "image" | "icon" => Kind::Image,
        "separator" => Kind::Line,
        other => Kind::Opaque(other),
    }
}

/// 画面の木に出す名前。名前の無い、文字だけの部品と役割を区別しない部品 (PDF のページなど) は、持っている文字を名前にする。
/// 子の部品の場所を示すだけの文字 (U+FFFC) は読む中身が無い。
fn shown_name(kind: &Kind, name: &str, content: Option<&str>) -> Text {
    match (kind, content) {
        (Kind::Label | Kind::Opaque(_), Some(content)) if name.is_empty() && content.chars().any(|c| c != '\u{fffc}') => text(content),
        _ => text(name),
    }
}

/// メニューの項目か。項目の動作 (`DoAction`) はその中で項目を実行するので、小窓を開く項目は閉じるまで返事をせず、その間の
/// 読み取りにも応えない。利用者と同じに、本物のポインタで押す。
pub(super) fn menu_item(role: u32) -> bool {
    let name = usize::try_from(role).ok().and_then(|role| ROLES.get(role));
    matches!(name, Some(&("menu item" | "check menu item" | "radio menu item")))
}

/// 押せるかどうか。書ける欄は本物のポインタで押すので、点がその最上位のウィンドウ `window` に当たる時だけ点を持つ。
/// メニューの項目も点で押すが、項目のある浮いたメニューは `window` と別のウィンドウなので、点にウィンドウがあればよい。
/// 他の部品は、動作を持てば名指しで押せる。
fn reach(node: &Node, window: Option<Id>, top_at: &impl Fn(Point) -> Option<Id>) -> Reach {
    if !(node.actions || node.editable) {
        return Reach::Inert;
    }
    if !node.states.has(State::SENSITIVE) {
        return Reach::Disabled;
    }
    let item = menu_item(node.role);
    if !(node.editable || item) {
        return Reach::Press;
    }
    match node.extents.and_then(Extents::centre) {
        None => Reach::OffScreen,
        Some(point) => match top_at(point) {
            Some(shown) if item || window == Some(shown) => Reach::At(point),
            Some(_) => Reach::Covered,
            None => Reach::OffScreen,
        },
    }
}

impl Accessibility {
    /// 見えている部品 `id` とその子孫。`window` はその部品を描く X の最上位のウィンドウ。
    fn element(&self, id: Id, window: Option<Id>, top_at: &impl Fn(Point) -> Option<Id>, presence: Presence) -> Option<Element> {
        let node = self.walk.node(id)?;
        if !presence.shows(node.states) {
            return None;
        }
        let kind = kind(node);
        let name = shown_name(&kind, &node.name, node.text.as_deref());
        let children = node.children.iter().filter_map(|&child| self.element(child, window, top_at, presence)).collect();
        Some(Element { id, kind, name, reach: reach(node, window, top_at), focused: node.states.has(State::FOCUSED), menu: Vec::new(), children })
    }

    /// X の画面の木 `shown` に、読んだ部品の木を入れる。`top_at` は点に見えている X の最上位のウィンドウを返す。
    #[must_use]
    pub fn scene(&self, shown: Scene, top_at: impl Fn(Point) -> Option<Id>) -> Scene {
        let mut windows = shown.windows;
        let mut taken = vec![false; windows.len()];
        let mut extra = Vec::new();
        let tops = self.walk.roots().iter().filter_map(|&root| self.walk.node(root)).flat_map(|application| {
            let presence = Presence::of(&application.toolkit, &application.version);
            application.children.iter().map(move |&top| (top, presence))
        });
        for (top, presence) in tops {
            let Some(node) = self.walk.node(top) else { continue };
            let title = text(&node.name);
            let same = windows.iter_mut().zip(&mut taken).find(|(window, taken)| !**taken && window.name == title);
            match same {
                Some((window, taken)) => {
                    if let Some(found) = self.element(top, Some(window.id), &top_at, presence) {
                        *window = found;
                        *taken = true;
                    }
                }
                None => extra.extend(self.element(top, None, &top_at, presence)),
            }
        }
        windows.extend(extra);
        Scene::new(windows)
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, shown_name, text};

    #[test]
    fn a_nameless_part_is_named_by_what_it_shows() {
        for kind in [Kind::Label, Kind::Opaque("page")] {
            assert_eq!(shown_name(&kind, "", Some("Hello")), text("Hello"));
            assert_eq!(shown_name(&kind, "name", Some("Hello")), text("name"));
            assert_eq!(shown_name(&kind, "", Some("\u{fffc}\u{fffc}")), text(""));
            assert_eq!(shown_name(&kind, "", None), text(""));
        }
        assert_eq!(shown_name(&Kind::Pane, "", Some("Hello")), text(""));
    }
}
