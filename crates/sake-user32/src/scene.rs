//! user32 の状態から画面の木 ([`sake_scene::Scene`]) を作る。状態を読むだけで、何も変えない。
//!
//! 木に載るのは、見える (自分と親の全てに WS_VISIBLE のある) ウィンドウである。押せるのは、マウスのメッセージを受けるものだけで、
//! 押す点は長方形の中央。その点の下で受けるウィンドウ ([`User::window_at`]) が子孫なら自分は押せず、それ以外の他の
//! ウィンドウなら隠れている。

use sake_user32_core::shapes::placed_in;
use sake_user32_core::template::Styles;
use sake_num::{Absent, OrAbsent};
use sake::win::kernel32::codepage::{cp932::Invalid, widen};
use sake_scene::{BarEntry, Check, Element, Id, Kind as Part, MenuEntry, Point as At, Reach, Scene, Text};

use sake_gdi32::windowed::written::Written;

use super::control::{Control, Kind};
use super::derived::Derived;
use super::inherited::Inherited;
use super::family::{Family, Role, WS_DISABLED};
use super::menu::Menus;
use super::menu::item::{Item, MFS_CHECKED, MFS_GRAYED};
use super::menu::tracking::Popup;
use sake_user32_core::popup::press_point;
use super::{Hwnd, Local, Point, User, Window};

/// ES_PASSWORD。
const ES_PASSWORD: u32 = 0x0020;
/// MF_SEPARATOR。
const MF_SEPARATOR: u32 = 0x0800;
/// MFS_DISABLED。
const MFS_DISABLED: u32 = 0x0002;
/// メニューの入れ子をたどる深さの上限 (自分を含むメニューは作れないが、表の値を信じて再帰しない)。
const MENU_DEPTH: u32 = 16;

/// `user` の画面の木。`locals` は全てのプロセスの、プロセスごとの状態 (クラスの名前を引く)。`drawn` は GDI で描いて見えている文字。
pub(crate) fn scene(user: &User, locals: &[&Local], drawn: &[(Hwnd, Vec<Written>)]) -> Scene {
    Scene::new(elements(user, &Seen { locals, drawn }, user.desktop.front_first(), false))
}

/// 木を作るときに読む、user32 のウィンドウの表の外の値。
struct Seen<'a> {
    /// 全てのプロセスの、プロセスごとの状態 (クラスの名前を引く)。
    locals: &'a [&'a Local],
    /// ウィンドウごとの、GDI で描いて見えている文字。
    drawn: &'a [(Hwnd, Vec<Written>)],
}

/// `windows` のうち見えるものの部品 (順は `windows` のまま)。
fn elements(user: &User, seen: &Seen<'_>, windows: &[Hwnd], stopped: bool) -> Vec<Element> {
    let mut found = Vec::new();
    for hwnd in windows {
        if user.window(hwnd.0).is_some_and(Window::visible)
            && let Some(element) = element(user, seen, *hwnd, stopped)
        {
            found.push(element);
        }
    }
    found
}

/// ウィンドウ `hwnd` と見える子孫。`stopped` は先祖のどれかが使えないか。
fn element(user: &User, seen: &Seen<'_>, hwnd: Hwnd, stopped: bool) -> Option<Element> {
    let window = user.window(hwnd.0)?;
    if let Some(popup) = user.popup_menu(hwnd) {
        return Some(popup_menu(user, window, popup));
    }
    let stopped = stopped || window.style & WS_DISABLED != 0;
    let child = matches!(window.family, Family::Child { .. });
    let text = Text::new(window.text.units());
    let (kind, name) = match user.inherited.get(&hwnd) {
        Some(Inherited::Tab(_)) => (Part::Tab, Text::default()),
        _ => part(user, seen.locals, (window, user.roles.of(hwnd)), child, &text),
    };
    let takes = match user.roles.of(hwnd) {
        Role::Control(control) => control.kind.presses() || crate::control::kind::plain_edit(&control.kind, Styles { style: window.style, ex_style: window.ex_style }),
        Role::Guest | Role::Derived(_) => true,
        Role::Dialog(_) | Role::Screen => false,
    };
    let focused = user.desktop.activation.foreground().is_some() && user.queues.get(&window.thread).is_some_and(|queue| queue.focus.hwnd() == Some(hwnd));
    let menu = bar(user, hwnd, window, stopped);
    // コンボボックスの中の Edit は、コンボボックスの値として載る。
    let inside = if matches!(kind, Part::ComboBox { .. }) { &[][..] } else { &window.children[..] };
    let mut children = written(user, seen.drawn, (hwnd, window), takes, stopped);
    children.extend(choices(user, hwnd, window, stopped));
    children.extend(elements(user, seen, inside, stopped));
    Some(Element { id: Id(hwnd.0), kind, name, reach: reach(user, hwnd, window.window, takes, stopped), focused, menu, children })
}

/// 一覧・選ぶ欄・タブの持つ項目。一覧と選ぶ欄の項目は押した結果をまだ扱えないので [`Reach::Inert`]。タブの見出しは、描いた
/// 長方形の中央を押せる。
fn choices(user: &User, hwnd: Hwnd, window: &Window, stopped: bool) -> Vec<Element> {
    let reach = if stopped { Reach::Disabled } else { Reach::Inert };
    let item = |bytes: &[u8], kind: Part, mnemonics: bool, reach: Reach| {
        let text = widen(bytes, user.code_page, Invalid::Replace).map(|units| Text::new(&units)).absent_default(Absent::Unset);
        let name = if mnemonics { text.without_mnemonic() } else { text };
        Element { id: Id(hwnd.0), kind, name, reach, focused: false, menu: Vec::new(), children: Vec::new() }
    };
    let listed = |(bytes, selected): (&[u8], bool)| item(bytes, Part::ListItem { selected }, false, reach);
    if let Some(Inherited::Tab(tab)) = user.inherited.get(&hwnd) {
        let client = window.client();
        let origin = sake_geom::Point { x: client.left, y: client.top };
        let pressed = |[left, top, right, bottom]: [i32; 4]| self::reach(user, hwnd, sake_user32_core::popup::on_screen(origin, crate::Rect { left, top, right, bottom }), true, stopped);
        return tab.headings().map(|heading| item(heading.text, Part::TabItem { selected: heading.selected }, true, match heading.at {
            Some(at) => pressed(at),
            // まだ描いていない見出しは押す点が無い。
            None => reach,
        })).collect();
    }
    match user.roles.of(hwnd) {
        Role::Control(Control { kind: Kind::ComboBox { list, .. }, .. }) => list.choices().map(listed).collect(),
        Role::Control(Control { kind: Kind::ListBox { state }, .. }) => state.list.items().iter().enumerate().map(|(at, item)| listed((&item.text[..], state.list.selected() == Some(at)))).collect(),
        Role::Derived(derived) => match &**derived {
            Derived::ListBox(items) => items.choices().map(listed).collect(),
            Derived::RichEdit(_) | Derived::Button { .. } | Derived::Static { .. } | Derived::Edit(_) | Derived::ComboBox(_) | Derived::DropList | Derived::Progress(_) => Vec::new(),
        },
        Role::Control(_) | Role::Guest | Role::Dialog(_) | Role::Screen => Vec::new(),
    }
}

/// ウィンドウのメニューの行。押す点は並べた項目の長方形の中央で、並べていない行は押せる項目にしない。
fn bar(user: &User, hwnd: Hwnd, window: &Window, stopped: bool) -> Vec<BarEntry> {
    let Some(menu) = user.bars.of(hwnd) else { return Vec::new() };
    let entries = entries(&user.menus, menu.handle, MENU_DEPTH);
    let origin = sake_geom::Point { x: window.window.left, y: window.window.top };
    let laid = menu.items.len() == entries.len();
    let mut found = Vec::new();
    for (position, entry) in entries.into_iter().enumerate() {
        let reach = match menu.items.get(position) {
            Some(row) if laid => reach(user, hwnd, sake_user32_core::popup::on_screen(origin, *row), true, stopped),
            Some(_) | None => Reach::Inert,
        };
        found.push(BarEntry { entry, reach });
    }
    found
}

/// 開いたポップアップと、区切りでない項目。項目の押す点は項目の長方形の中央で、追跡の輪がマウスを捕まえているので
/// 重なりは見ない。
fn popup_menu(user: &User, window: &Window, popup: &Popup) -> Element {
    let window_of = popup.hwnd;
    let items = user.menus.get(popup.menu.0).map(|menu| &menu.items[..]).absent(Absent::NotFound, &[]);
    let (width, height) = user.desktop.screen().size();
    let mut children = Vec::new();
    let selected = user.popup_selected(window_of);
    for (position, (item, row)) in (0u32..).zip(items.iter().zip(&popup.rows)) {
        if item.kind.has(MF_SEPARATOR) {
            continue;
        }
        let text = item.text.as_deref().map(Text::new).absent_default(Absent::Unset);
        let (name, _) = text.split_tab();
        let middle = press_point(sake_geom::Point { x: window.window.left, y: window.window.top }, *row);
        let point = At { x: middle.x, y: middle.y };
        let reach = if item.state.has(MFS_GRAYED | MFS_DISABLED) {
            Reach::Disabled
        } else if point.x < 0 || point.y < 0 || point.x >= width || point.y >= height {
            Reach::OffScreen
        } else {
            Reach::At(point)
        };
        let kind = Part::MenuItem { checked: item.state.has(MFS_CHECKED), submenu: item.sub.is_some(), selected: selected == Some(position) };
        children.push(Element { id: Id(popup.hwnd.0), kind, name: name.without_mnemonic(), reach, focused: false, menu: Vec::new(), children: Vec::new() });
    }
    Element { id: Id(popup.hwnd.0), kind: Part::UndrawnMenu, name: Text::default(), reach: Reach::Inert, focused: false, menu: Vec::new(), children }
}

/// ウィンドウ `hwnd` に GDI で描いた文字の部品 (描いた順)。押すと `hwnd` が受ける。
fn written(user: &User, drawn: &[(Hwnd, Vec<Written>)], (hwnd, window): (Hwnd, &Window), takes: bool, stopped: bool) -> Vec<Element> {
    let mut found = Vec::new();
    for (owner, texts) in drawn {
        if *owner != hwnd {
            continue;
        }
        for text in texts {
            let (kind, name) = match text.units.as_deref() {
                Some(units) => (Part::Drawn, Text::new(units)),
                None => (Part::Opaque("glyphs"), Text::default()),
            };
            // 描いた文字はクライアントの座標なので、画面の座標にする。
            let origin = window.client();
            let area = text.area;
            let rect = placed_in(origin, area);
            let reach = reach(user, hwnd, rect, takes, stopped);
            found.push(Element { id: Id(hwnd.0), kind, name, reach, focused: false, menu: Vec::new(), children: Vec::new() });
        }
    }
    found
}

/// ウィンドウの役割と名前。
fn part(user: &User, locals: &[&Local], (window, role): (&Window, &Role), child: bool, text: &Text) -> (Part, Text) {
    let plain = || text.without_mnemonic();
    match role {
        Role::Derived(derived) if matches!(**derived, Derived::ListBox(_)) => (Part::ListBox, Text::default()),
        Role::Guest | Role::Derived(_) if child => (Part::Pane, text.clone()),
        Role::Guest | Role::Derived(_) => (Part::Window, text.clone()),
        Role::Dialog(_) => (Part::Dialog, text.clone()),
        Role::Screen => (Part::Video, text.clone()),
        Role::Control(Control { kind, .. }) => match kind {
            Kind::PushButton { default } => (Part::Button { default: *default }, plain()),
            Kind::OwnerButton => (Part::Button { default: false }, plain()),
            Kind::CheckBox { checked, .. } => (Part::CheckBox { check: if *checked { Check::On } else { Check::Off } }, plain()),
            Kind::GroupBox => (Part::Group, plain()),
            Kind::TextStatic | Kind::MessageText => (Part::Label, plain()),
            Kind::Edit { .. } => {
                let value = (window.style & ES_PASSWORD == 0).then(|| text.clone());
                (Part::Edit { value }, Text::default())
            }
            Kind::ListBox { .. } => (Part::ListBox, Text::default()),
            Kind::ComboBox { .. } => {
                let inner = window.children.first().and_then(|edit| user.window(edit.0));
                let value = inner.map(|edit| Text::new(edit.text.units())).absent_default(Absent::NotFound);
                (Part::ComboBox { value }, Text::default())
            }
            Kind::Progress { low, high, pos } => {
                let number = |value: i32| Text::new(&value.to_string().encode_utf16().collect::<Vec<_>>());
                (Part::Progress { low: number(*low), high: number(*high), position: Some(number(*pos)) }, Text::default())
            }
            Kind::ThemedProgress { bar } => {
                let number = |value: i32| Text::new(&value.to_string().encode_utf16().collect::<Vec<_>>());
                (Part::Progress { low: number(bar.low), high: number(bar.high), position: Some(number(bar.pos)) }, Text::default())
            }
            Kind::ImageStatic { .. } | Kind::IconStatic { .. } => (Part::Image, Text::default()),
            Kind::EtchedStatic { .. } | Kind::FrameStatic => (Part::Line, Text::default()),
            // RICHEDIT の文書は持っていないので、中身を読める入力欄とは言わない。
            Kind::RichEdit { .. } => (Part::Opaque(class_role(locals, window.atom)), Text::default()),
            Kind::ScrollBar { held, .. } => {
                let number = |value: i32| Text::new(&value.to_string().encode_utf16().collect::<Vec<_>>());
                (Part::Slider { value: number(held.range.pos), low: number(held.range.min), high: number(held.range.max) }, Text::default())
            }
        },
    }
}

/// 中身を読み取れないコントロールの役割の名前。
fn class_role(locals: &[&Local], atom: u16) -> &'static str {
    let name = locals.iter().find_map(|local| local.classes.get(&atom)).map(|class| &class.key[..]);
    if name.is_some_and(|name| name.starts_with(b"RICHEDIT")) { "richedit" } else { "control" }
}

/// ウィンドウ `hwnd` の、画面の長方形 `rect` の所を押せるか。
fn reach(user: &User, hwnd: Hwnd, rect: crate::Rect, takes: bool, stopped: bool) -> Reach {
    if stopped {
        return Reach::Disabled;
    }
    if !takes {
        return Reach::Inert;
    }
    let middle = |low: i32, high: i32| low.midpoint(high);
    let point = Point { x: middle(rect.left, rect.right), y: middle(rect.top, rect.bottom) };
    let (width, height) = user.desktop.screen().size();
    if point.x < 0 || point.y < 0 || point.x >= width || point.y >= height {
        return Reach::OffScreen;
    }
    let Some(hit) = user.window_at(point) else { return Reach::Covered };
    if hit == hwnd {
        Reach::At(At { x: point.x, y: point.y })
    } else if descends(user, hit, hwnd) {
        // 中央を押すと子が受けるので、このウィンドウそのものは押せない (子を操作する)。
        Reach::Inert
    } else {
        Reach::Covered
    }
}

/// `hwnd` が `above` の子孫か。
fn descends(user: &User, hwnd: Hwnd, above: Hwnd) -> bool {
    let mut current = hwnd;
    while let Some(parent) = user.parent_of(current) {
        if parent == above {
            return true;
        }
        current = parent;
    }
    false
}

/// メニュー `handle` の項目。
fn entries(menus: &Menus, handle: u32, depth: u32) -> Vec<MenuEntry> {
    let Some(depth) = depth.checked_sub(1) else { return Vec::new() };
    menus.get(handle).map(|menu| menu.items.iter().map(|item| entry(menus, item, depth)).collect()).absent_default(Absent::NotFound)
}

/// メニューの項目一つ。
fn entry(menus: &Menus, item: &Item, depth: u32) -> MenuEntry {
    if item.kind.has(MF_SEPARATOR) {
        return MenuEntry::Separator;
    }
    let text = item.text.as_deref().map(Text::new).absent_default(Absent::Unset);
    let (name, shortcut) = text.split_tab();
    MenuEntry::Item {
        name: name.without_mnemonic(),
        shortcut,
        command: item.sub.is_none().then_some(item.id),
        checked: item.state.has(MFS_CHECKED),
        disabled: item.state.has(MFS_GRAYED | MFS_DISABLED),
        items: item.sub.map(|sub| entries(menus, sub, depth)).absent_default(Absent::Unset),
    }
}
