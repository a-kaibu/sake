//! komodaru/kikizake の mac/objc/appkit-nib の nib を `Interface::read` が読んだ形 (sake-nib の試験が
//! 実機の記録と比べる) から、画面の状態を作る。

use proptest::prelude::*;
use sake_nib::{Connection, Interface, Item, Kind as NibKind, Menu, MenuItem, Rect, Reference, Style, View, Window};

use super::{Need, Placed, Program, Unplaced, needs, places};
use crate::appkit::views::{Action, Kind, Pressed, Screen, Target, Toggle};

fn view(id: u32, kind: NibKind, children: Vec<View>) -> View {
    View { id: Reference(id), kind, frame: Rect::default(), enabled: true, children }
}

fn button(title: &str, style: Style, on: bool) -> NibKind {
    NibKind::Button { title: title.to_owned(), style, on, bezel: 1 }
}

fn field(text: &str, editable: bool) -> NibKind {
    NibKind::TextField { text: text.to_owned(), editable, selectable: editable, bordered: false, bezeled: editable, background: false }
}

fn entry(id: u32, title: &str, key: &str, submenu: Option<Menu>) -> MenuItem {
    MenuItem { id: Reference(id), title: title.to_owned(), key: key.to_owned(), modifiers: 1 << 20, separator: false, enabled: true, submenu }
}

fn recorded() -> Interface {
    let content = view(11, NibKind::Plain, vec![view(13, button("OK", Style::Push, false), Vec::new()), view(20, field("hello", true), Vec::new()), view(36, button("Check", Style::Check, true), Vec::new())]);
    let window = Window { id: Reference(6), class: "NSWindow".to_owned(), title: "Form".to_owned(), style: 3, content_rect: Rect::default(), visible: true, content };
    let file = Menu { id: Reference(77), title: "File".to_owned(), main: false, items: vec![entry(54, "Open", "o", None)] };
    let main = Menu { id: Reference(71), title: "Main Menu".to_owned(), main: true, items: vec![entry(74, "File", "", Some(file))] };
    let connections = vec![Connection::Action { control: Reference(13), target: Some(Reference(2)), action: "press:".to_owned() }];
    Interface { owner: Reference(2), owner_class: "Owner".to_owned(), application: None, items: vec![Item::Window(window), Item::Menu(main)], connections }
}

fn placed(interface: &Interface) -> Placed {
    let mut placed = Placed::default();
    for (id, _) in needs(interface) {
        placed.0.insert(id.0, 0x1000 + u64::from(id.0));
    }
    placed
}

#[test]
fn the_recorded_interface_becomes_the_screen() {
    let interface = recorded();
    let needed: Vec<Need> = needs(&interface).into_iter().map(|(_, need)| need).collect();
    assert_eq!(needed, [Need::Window, Need::View, Need::Button, Need::Field, Need::Button, Need::Menu, Need::Item, Need::Menu, Need::Item]);
    let mut screen = Screen::default();
    assert_eq!(screen.load(&interface, &placed(&interface)), Ok(()));
    let window = screen.windows.get(&0x1006).expect("window");
    assert_eq!((window.title.clone(), window.visible, window.closable), ("Form".encode_utf16().collect::<Vec<_>>(), false, true));
    assert_eq!(screen.views.get(&0x100B).expect("view").subviews, [0x100D, 0x1014, 0x1024]);
    assert!(matches!(&screen.views.get(&0x1024).expect("view").kind, Kind::Button { toggle: Toggle::Two(true), .. }));
    assert_eq!(screen.menus.main, 0x1047);
    assert_eq!(screen.menus.items.get(&0x104A).expect("item").submenu, Some(0x104D));
    assert!(screen.connect(0x100D, Target(0x9000), Action(0x77)));
    assert!(screen.connect(0x1036, Target(0), Action(0x77)));
    assert!(!screen.connect(0x1014, Target(0x9000), Action(0x77)));
    screen.order_front(0x1006);
    let serial = screen.views.get(&0x100D).expect("view").serial;
    assert_eq!(screen.press(serial), Ok(Pressed::Send { target: Target(0x9000), action: Action(0x77), sender: 0x100D }));
    // (欄が一つの窓は、出すとその欄が入力先になる)
    assert_eq!(screen.focus, Some(0x1014));
}

#[test]
fn what_cannot_be_shown_is_named() {
    let interface = recorded();
    let mut missing = placed(&interface);
    missing.0.remove(&13);
    assert_eq!(Screen::default().load(&interface, &missing), Err(Unplaced::Address(Reference(13))));
    let mut disabled = recorded();
    if let Item::Window(window) = &mut disabled.items[0] {
        window.content.children[0].enabled = false;
    }
    assert_eq!(Screen::default().load(&disabled, &placed(&disabled)), Err(Unplaced::Disabled(Reference(13))));
}

proptest! {
    #[test]
    fn a_nib_is_looked_for_in_the_bundle(root in "(/[a-z]{1,6}){0,3}", program in "[a-z]{1,6}", name in "[a-z]{1,6}", bundled in any::<bool>(), suffixed in any::<bool>()) {
        let (directory, resources) = if bundled {
            (format!("{root}/A.app/Contents/MacOS"), format!("{root}/A.app/Contents/Resources"))
        } else {
            (format!("{root}/x"), format!("{root}/x"))
        };
        let path = format!("{directory}/{program}");
        let asked = if suffixed { format!("{name}.nib") } else { name.clone() };
        let expected = ["/", "/Base.lproj/", "/en.lproj/"].map(|folder| format!("{resources}{folder}{name}.nib").into_bytes());
        prop_assert_eq!(places(Program(path.as_bytes()), &asked), expected);
    }

    #[test]
    fn every_needed_object_is_loaded_once(labels in proptest::collection::vec("[a-z]{0,5}", 0..5), shared in any::<bool>(), control in any::<u64>()) {
        let children: Vec<View> = (100..).zip(&labels).map(|(id, label)| view(id, field(label, false), Vec::new())).collect();
        let mut interface = recorded();
        if let Item::Window(window) = &mut interface.items[0] {
            window.content.children = children;
        }
        let mut placed = placed(&interface);
        if shared {
            for at in placed.0.values_mut() {
                *at = 0x2000;
            }
        }
        let mut screen = Screen::default();
        let loaded = screen.load(&interface, &placed);
        prop_assert_eq!(loaded.is_ok(), !shared);
        if !shared {
            prop_assert_eq!(screen.views.len(), labels.len().saturating_add(1));
            prop_assert_eq!(screen.connect(control, Target(1), Action(2)), screen.menus.items.contains_key(&control));
        }
    }
}
