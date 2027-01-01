//! 記録の nib から組んだ画面が、同じ nib を本物の macOS が読み込んで答えたもの
//! (komodaru/kikizake の mac/objc/golden/appkit-nib.stdout) と一致する。

use proptest::prelude::*;

use super::record;
use super::writing::Model;
use crate::{Archive, Connection, Interface, Item, Kind, Menu, Rect, Style, View, Window};

/// appkit-nib の記録の中身の nib。
fn recorded() -> Model {
    record::read(include_str!("../../testdata/appkit-nib.nib.txt"))
}

fn read() -> Interface {
    let archive = Archive::parse(&recorded().bytes()).expect("archive");
    Interface::read(&archive).expect("interface")
}

fn window(interface: &Interface) -> &Window {
    for item in &interface.items {
        if let Item::Window(window) = item {
            return window;
        }
    }
    panic!("no window")
}

fn menu(interface: &Interface) -> &Menu {
    for item in &interface.items {
        if let Item::Menu(menu) = item {
            return menu;
        }
    }
    panic!("no menu")
}

fn at(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect { x, y, width, height }
}

#[test]
fn the_recorded_window_and_its_controls() {
    let interface = read();
    let window = window(&interface);
    assert_eq!((window.title.as_str(), window.style, window.visible, window.class.as_str()), ("Form", 3, true, "NSWindow"));
    assert_eq!((window.content_rect.width, window.content_rect.height), (320.0, 200.0));
    let mut views: Vec<(&Kind, Rect)> = Vec::new();
    for View { kind, frame, enabled, children, .. } in &window.content.children {
        assert!(*enabled && children.is_empty());
        views.push((kind, *frame));
    }
    let button = |title: &str, style, on, bezel| Kind::Button { title: title.to_owned(), style, on, bezel };
    // (入力欄は編集でき、枠を持ち、背景を描く。名札はどれも無い)
    let field = |text: &str, editable| Kind::TextField { text: text.to_owned(), editable, selectable: editable, bordered: false, bezeled: editable, background: editable };
    assert_eq!(
        views,
        [
            (&button("OK", Style::Push, false, 1), at(20.0, 20.0, 80.0, 32.0)),
            (&field("hello", true), at(20.0, 120.0, 200.0, 22.0)),
            (&field("Name", false), at(20.0, 160.0, 100.0, 17.0)),
            (&button("Check", Style::Check, true, 2), at(20.0, 70.0, 100.0, 18.0)),
        ]
    );
}

#[test]
fn the_recorded_menu() {
    let interface = read();
    let menu = menu(&interface);
    assert_eq!((menu.title.as_str(), menu.main, menu.items.len()), ("Main Menu", true, 1));
    let file = &menu.items[0];
    assert_eq!((file.title.as_str(), file.key.as_str(), file.modifiers), ("File", "", 1 << 20));
    let inner = file.submenu.as_ref().expect("submenu");
    assert_eq!((inner.title.as_str(), inner.main, inner.items.len()), ("File", false, 1));
    assert_eq!((inner.items[0].title.as_str(), inner.items[0].key.as_str(), inner.items[0].modifiers), ("Open", "o", 1 << 20));
}

#[test]
fn the_recorded_connections() {
    let interface = read();
    assert_eq!(interface.owner_class, "Owner");
    assert!(interface.application.is_some());
    let window = window(&interface);
    let views = &window.content.children;
    let file = &menu(&interface).items[0];
    let inner = file.submenu.as_ref().expect("submenu");
    let owner = interface.owner;
    let outlet = |destination, name: &str| Connection::Outlet { source: owner, destination, name: name.to_owned() };
    assert_eq!(
        interface.connections,
        [
            outlet(views[1].id, "field"),
            outlet(window.id, "window"),
            Connection::Action { control: views[0].id, target: Some(owner), action: "press:".to_owned() },
            Connection::Action { control: inner.items[0].id, target: None, action: "press:".to_owned() },
        ]
    );
}

proptest! {
    #[test]
    fn a_changed_archive_is_read_or_refused(
        thing in any::<prop::sample::Index>(),
        field in any::<prop::sample::Index>(),
        to in any::<prop::sample::Index>(),
    ) {
        let mut model = recorded();
        let count = model.things.len();
        let target = u32::try_from(to.index(count)).expect("short");
        let changed = thing.index(count);
        let fields = &mut model.things[changed].fields;
        if !fields.is_empty() {
            let at = field.index(fields.len());
            fields[at].1 = super::Value::Object(super::Reference(target));
        }
        let archive = Archive::parse(&model.bytes()).expect("archive");
        let read = Interface::read(&archive);
        prop_assert!(read.is_ok() || read.is_err());
    }
}

/// `NSApplicationMain` の試験の nib: デリゲートは `NSClassSwapper` に包まれた自分のクラスで、持ち主はアプリ。
#[test]
fn a_custom_class_wrapped_for_swapping_is_a_custom_object() {
    let archive = Archive::parse(&record::read(include_str!("../../testdata/appkit-appmain.nib.txt")).bytes()).expect("archive");
    let interface = Interface::read(&archive).expect("interface");
    let custom: Vec<&str> = interface.items.iter().filter_map(|item| match item { Item::Custom { class, .. } => Some(class.as_str()), Item::Window(_) | Item::Menu(_) => None }).collect();
    assert_eq!(custom, ["AppDelegate"]);
}
