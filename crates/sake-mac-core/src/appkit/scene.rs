//! 窓と部品の状態から、エージェントの読む画面の木 ([`sake_scene::Scene`]) を作る。
//!
//! 部品は点でなく名指しで押す (macOS のアクセシビリティの操作と同じく、重なりや字の幅によらない)。

use sake_scene::{Check, Element, Id, Kind as Role, Reach, Scene, Text};

use super::range::Amount;
use super::views::{Kind, Look, Screen, Sheet, Style, Toggle, Switch};

/// 部品の木の深さの上限。
const DEPTH: u32 = 64;

/// ボタンの状態の印。
const fn mark(toggle: Toggle) -> Check {
    match toggle {
        Toggle::Two(false) => Check::Off,
        Toggle::Two(true) => Check::On,
        Toggle::Three(check) => check,
    }
}

/// スイッチの印。
const fn switched(switch: Switch) -> Check {
    match switch.state() {
        0 => Check::Off,
        -1 => Check::Mixed,
        _ => Check::On,
    }
}

/// 画面の木の数。
fn shown(amount: Amount) -> Text {
    Text::new(&amount.written())
}

/// 部品 `at` の要素。
fn element(screen: &Screen, at: u64, depth: u32) -> Option<Element> {
    let view = screen.views.get(&at)?;
    let (kind, name, reach) = match &view.kind {
        Kind::Slider { slider, .. } => {
            let ends = slider.ends();
            (Role::Slider { value: shown(slider.value()), low: shown(ends.low), high: shown(ends.high) }, Text::new(&[]), Reach::Press)
        }
        Kind::Bar { bar, .. } => {
            let ends = bar.ends();
            (Role::Progress { low: shown(ends.low), high: shown(ends.high), position: (!bar.indeterminate).then(|| shown(bar.value())) }, Text::new(&[]), Reach::Inert)
        }
        Kind::Level { level } => (Role::Progress { low: shown(level.ends.low), high: shown(level.ends.high), position: Some(shown(level.value)) }, Text::new(&[]), Reach::Inert),
        Kind::Switch { switch, .. } => (Role::Switch { check: switched(*switch) }, Text::new(&[]), Reach::Press),
        Kind::View => (Role::Pane, Text::new(&[]), Reach::Inert),
        Kind::Field { value, style: Style { editable: true, .. }, .. } => (Role::Edit { value: Some(Text::new(value)) }, Text::new(&[]), Reach::Press),
        Kind::Field { value, .. } => (Role::Label, Text::new(value), Reach::Inert),
        Kind::Button { title, look: Look::Push, .. } => (Role::Button { default: false }, Text::new(title), Reach::Press),
        Kind::Button { title, look: Look::CheckBox | Look::Toggle, toggle, .. } => (Role::CheckBox { check: mark(*toggle) }, Text::new(title), Reach::Press),
        Kind::Button { title, look: Look::Radio, toggle, .. } => (Role::RadioButton { check: mark(*toggle) }, Text::new(title), Reach::Press),
    };
    let children = if depth < DEPTH { view.subviews.iter().filter_map(|below| element(screen, *below, depth.wrapping_add(1))).collect() } else { Vec::new() };
    Some(Element { id: Id(view.serial), kind, name, reach, focused: screen.focus == Some(at), menu: Vec::new(), children })
}

/// シート `sheet` の要素。
fn dialog(screen: &Screen, sheet: &Sheet) -> Element {
    // (初めに足したボタンが Enter で押される)
    let first = sheet.answers.first().and_then(|answer| screen.views.get(&answer.button)).map(|view| Id(view.serial));
    let mut children: Vec<_> = element(screen, sheet.content, 0).map(|content| content.children).into_iter().flatten().collect();
    for child in &mut children {
        if Some(child.id) == first {
            child.kind = Role::Button { default: true };
        }
    }
    Element { id: Id(sheet.serial), kind: Role::Dialog, name: Text::new(&"alert".encode_utf16().collect::<Vec<_>>()), reach: Reach::Inert, focused: false, menu: Vec::new(), children }
}

/// 出ている窓の木 (前のものから)。
///
/// # 契約
/// - 後: 出ている窓ごとに、中身の部品の下の部品を足した順に並べる @test(sake-mac-core appkit::views::tests::typing_goes_to_the_only_field)
#[must_use]
pub fn scene(screen: &Screen) -> Scene {
    let mut shown: Vec<_> = screen.windows.values().filter(|window| window.visible).collect();
    shown.sort_by_key(|window| core::cmp::Reverse(window.raised));
    let windows = shown.into_iter().map(|window| {
        let mut children: Vec<_> = element(screen, window.content, 0).map(|content| content.children).into_iter().flatten().collect();
        // (付いたシートは窓の下の対話の枠。読み上げの名前は "alert")
        children.extend(screen.sheets.iter().filter(|(found, _)| screen.windows.get(found).is_some_and(|found| found.serial == window.serial)).map(|(_, sheet)| dialog(screen, sheet)));
        Element { id: Id(window.serial), kind: Role::Window, name: Text::new(&window.title), reach: Reach::Inert, focused: false, menu: Vec::new(), children }
    });
    Scene::new(windows.collect())
}
