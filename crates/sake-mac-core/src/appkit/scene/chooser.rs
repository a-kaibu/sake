//! フォントのパネルの二つの一覧の、画面の木。

use sake_scene::{Element, Id, Kind as Role, Reach, Text};

use crate::appkit::views::{FAMILIES, Screen, faces, style};

fn text(value: &str) -> Text {
    Text::new(&value.encode_utf16().collect::<Vec<_>>())
}

pub(super) fn element(id: u32, kind: Role, name: &str, reach: Reach, children: Vec<Element>) -> Element {
    Element { id: Id(id), kind, name: text(name), reach, focused: false, menu: Vec::new(), children }
}

/// 窓 `window` がフォントのパネルなら、その中身。
pub(super) fn contents(screen: &Screen, window: u64) -> Vec<Element> {
    let Some(chooser) = screen.chooser.filter(|chooser| chooser.window == window) else { return Vec::new() };
    let chosen = chooser.chosen;
    let mut families = Vec::new();
    for (index, family) in FAMILIES.into_iter().enumerate() {
        let selected = chosen.is_some_and(|chosen| faces(chosen.family) == faces(family));
        let name = faces(family).first().map(|face| face.family_name()).into_iter().collect::<String>();
        families.push(element(chooser.family_item(index), Role::ListItem { selected }, &name, Reach::Press, Vec::new()));
    }
    let mut shown = vec![element(chooser.family_list(), Role::ListBox, "Family", Reach::Inert, families)];
    match chosen {
        Some(chosen) => {
            let listed = faces(chosen.family).iter().enumerate();
            let items = listed.map(|(index, &face)| element(chooser.face_item(index), Role::ListItem { selected: face == chosen }, style(face), Reach::Press, Vec::new())).collect();
            shown.push(element(chooser.face_list(), Role::ListBox, "Typeface", Reach::Inert, items));
        }
        // (書体の一覧の所に出る文)
        None => shown.push(element(chooser.face_list(), Role::Label, "Please select a font.", Reach::Inert, Vec::new())),
    }
    shown
}
