use proptest::prelude::*;

use super::{BarEntry, Check, Element, Id, Kind, MenuEntry, Miss, Point, Reach, Scene, Selector, Text, Unreadable};

fn part(id: u32, kind: Kind, name: &str, children: Vec<Element>) -> Element {
    Element { id: Id(id), kind, name: name.into(), reach: Reach::Inert, focused: false, menu: Vec::new(), children }
}

/// サロゲートと引用符を含む、どんな単位の並びも。
fn text() -> impl Strategy<Value = Text> {
    proptest::collection::vec(prop_oneof![any::<u16>(), 0xD800u16..0xE000, Just(0x22), Just(0x5C), Just(0x26), Just(0x0A)], 0..8).prop_map(|units| Text::new(&units))
}

fn kind() -> impl Strategy<Value = Kind> {
    prop_oneof![
        Just(Kind::Window),
        Just(Kind::Label),
        any::<bool>().prop_map(|default| Kind::Button { default }),
        prop_oneof![Just(Check::Off), Just(Check::On), Just(Check::Mixed)].prop_map(|check| Kind::CheckBox { check }),
        prop_oneof![Just(Check::Off), Just(Check::On)].prop_map(|check| Kind::RadioButton { check }),
        prop_oneof![Just(Check::Off), Just(Check::On), Just(Check::Mixed)].prop_map(|check| Kind::Switch { check }),
        proptest::option::of(text()).prop_map(|value| Kind::Edit { value }),
    ]
}

/// ハンドルを持たない木の形。
#[derive(Clone, Debug)]
struct Shape(Kind, String, Vec<Shape>);

fn shape() -> impl Strategy<Value = Shape> {
    let leaf = (kind(), "[ab\" \n]{0,2}").prop_map(|(kind, name)| Shape(kind, name, Vec::new()));
    leaf.prop_recursive(3, 24, 4, |inner| (kind(), "[ab]{0,2}", proptest::collection::vec(inner, 0..4)).prop_map(|(kind, name, children)| Shape(kind, name, children)))
}

/// 前から順にハンドルを振る。
fn numbered(shape: &Shape, next: &mut u32) -> Element {
    let id = *next;
    *next = next.saturating_add(1);
    let children = shape.2.iter().map(|child| numbered(child, next)).collect();
    part(id, shape.0.clone(), &shape.1, children)
}

fn scene() -> impl Strategy<Value = (Scene, u32)> {
    proptest::collection::vec(shape(), 0..4).prop_map(|shapes| {
        let mut next = 0;
        let windows = shapes.iter().map(|shape| numbered(shape, &mut next)).collect();
        (Scene::new(windows), next)
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 500, ..ProptestConfig::default() })]

    /// 文字列から作った文字の UTF-8 は、元の文字列のバイト。値を持つ欄の値は中身で、他の部品は名前。
    #[test]
    fn text_is_written_as_utf8_and_fields_answer_their_value(name in "\\PC{0,8}", held in "\\PC{0,8}") {
        prop_assert_eq!(Text::from(name.as_str()).to_wtf8(), name.as_bytes());
        let field = part(1, Kind::Edit { value: Some(held.as_str().into()) }, &name, Vec::new());
        prop_assert_eq!(field.value(), &Text::from(held.as_str()));
        let label = part(2, Kind::Label, &name, Vec::new());
        prop_assert_eq!(label.value(), &Text::from(name.as_str()));
    }

    /// どんな単位の並びも、引用符の中に書いて読むと元に戻る。タブで分けた二つは、つなぐと元に戻る。
    #[test]
    fn text_comes_back_from_its_quotes_and_its_halves(text in text(), letters in proptest::collection::vec(prop_oneof![Just(9u16), 0x40u16..0x43], 0..6), raw in "[a\"\\\\nu{}0]{0,8}") {
        prop_assert_eq!(Text::unquote(&text.to_string()), Some(text));
        // 読めたものは、書き直して読んでも同じ (書き方は一通りでない)。
        if let Some(read) = Text::unquote(&format!("\"{raw}\"")) {
            prop_assert_eq!(Text::unquote(&read.to_string()), Some(read));
        }
        let tab = letters.iter().position(|letter| *letter == 9);
        let halves = tab.map_or((Text::new(&letters), None), |tab| (Text::new(&letters[..tab]), Some(Text::new(letters[tab..].split_first().unwrap().1))));
        prop_assert_eq!(Text::new(&letters).split_tab(), halves);
    }

    /// 部品は親から先に前から並び、どの部品も一度だけ現れる。
    #[test]
    fn elements_are_listed_once_in_order((scene, count) in scene()) {
        let ids: Vec<u32> = scene.elements().map(|element| element.id.0).collect();
        prop_assert_eq!(ids, (0..count).collect::<Vec<_>>());
    }

    /// 文字にすると、メニューの無い木は一つの部品が一行になる (名前に改行や引用符があっても)。
    #[test]
    fn one_line_per_element((scene, count) in scene()) {
        prop_assert_eq!(scene.to_string().lines().count(), usize::try_from(count).unwrap());
    }

    /// 名指しで見つかるのは合う部品がただ一つのときだけで、二つ以上なら合う全てのハンドルを返す。
    #[test]
    fn find_answers_only_a_unique_element((scene, _) in scene(), name in "[ab]{0,2}", role in proptest::option::of(prop_oneof![Just("button"), Just("text"), Just("window")])) {
        let name = Text::from(name.as_str());
        let selector = Selector::Named { role: role.map(str::to_owned), name: name.clone() };
        let matching: Vec<Id> = scene
            .elements()
            .filter(|element| element.name == name && role.is_none_or(|role| element.kind.name() == role))
            .map(|element| element.id)
            .collect();
        match scene.find(&selector) {
            Ok(found) => prop_assert_eq!(matching, vec![found.id]),
            Err(Miss::Nothing) => prop_assert!(matching.is_empty()),
            Err(Miss::Several(ids)) => {
                prop_assert!(ids.len() >= 2);
                prop_assert_eq!(ids, matching);
            }
        }
    }

    /// ハンドルの名指しは、その部品を返す。
    #[test]
    fn a_handle_finds_its_element((scene, count) in scene(), at in any::<u32>()) {
        let id = Id(at.checked_rem(count.saturating_add(2)).unwrap());
        let found = scene.find(&Selector::Id(id));
        prop_assert_eq!(found.map(|element| element.id).ok(), (id.0 < count).then_some(id));
    }

    /// 名指しは、書いて読むと元に戻る。
    #[test]
    fn selectors_return(id in any::<u32>(), role in proptest::option::of("[a-z]{1,8}"), name in text()) {
        for selector in [Selector::Id(Id(id)), Selector::Named { role: role.clone(), name: name.clone() }] {
            prop_assert_eq!(selector.to_string().parse::<Selector>(), Ok(selector));
        }
    }

    /// どんな文字を読んでも止まらない。
    #[test]
    fn any_text_is_read_or_refused(text in ".{0,20}") {
        match text.parse::<Selector>() {
            Ok(selector) => prop_assert_eq!(selector.to_string().parse::<Selector>(), Ok(selector)),
            Err(refused) => prop_assert_eq!(refused, Unreadable),
        }
    }

    /// `&` を二重にした文字から印を除くと、元の文字に戻る。
    #[test]
    fn doubled_ampersands_return(text in "[a&b]{0,10}") {
        prop_assert_eq!(Text::from(text.replace('&', "&&").as_str()).without_mnemonic(), Text::from(text.as_str()));
    }
}

#[test]
fn mnemonics_are_removed() {
    for (marked, plain) in [("&Open", "Open"), ("A && B", "A & B"), ("Save &As...", "Save As...")] {
        assert_eq!(Text::from(marked).without_mnemonic(), Text::from(plain));
    }
}

#[test]
fn an_edit_takes_the_name_of_the_label_before_it() {
    let edit = |id| part(id, Kind::Edit { value: Some(Text::default()) }, "", Vec::new());
    let dialog = part(1, Kind::Dialog, "d", vec![part(2, Kind::Label, "Name:", Vec::new()), edit(3), edit(4)]);
    let scene = Scene::new(vec![dialog]);
    let names: Vec<Text> = scene.elements().map(|element| element.name.clone()).collect();
    assert_eq!(names, ["d", "Name:", "Name:", ""].map(Text::from));
}

#[test]
fn the_text_form_shows_state_and_menu() {
    let mut window = part(
        1,
        Kind::Window,
        "App",
        vec![
            part(2, Kind::Button { default: true }, "OK", Vec::new()),
            part(3, Kind::CheckBox { check: Check::On }, "Loud", Vec::new()),
            part(4, Kind::Edit { value: Some("a\nb".into()) }, "", Vec::new()),
        ],
    );
    window.children[0].reach = Reach::At(Point { x: 1, y: 2 });
    window.children[0].focused = true;
    window.children[1].reach = Reach::Disabled;
    window.menu = vec![BarEntry {
        reach: Reach::Inert,
        entry: MenuEntry::Item {
        name: "File".into(),
        shortcut: None,
        command: None,
        checked: false,
        disabled: false,
        items: vec![
            MenuEntry::Item { name: "Save".into(), shortcut: Some("Ctrl+S".into()), command: Some(7), checked: false, disabled: true, items: Vec::new() },
            MenuEntry::Separator,
        ],
    },
    }];
    assert_eq!(
        Scene::new(vec![window]).to_string(),
        "window \"App\" #1\n  menu\n    menuitem \"File\"\n      menuitem \"Save\" key=\"Ctrl+S\" command=7 [disabled]\n      separator\n  button \"OK\" #2 [default] [focused]\n  checkbox \"Loud\" #3 [checked] [disabled]\n  edit \"\" #4 value=\"a\\nb\"\n",
    );
}

#[test]
fn a_lone_surrogate_and_a_quote_stay_on_one_line() {
    let text = Text::new(&[0x41, 0xD800, 0x22]);
    assert_eq!(text.to_string(), "\"A\\u{d800}\\\"\"");
    assert_eq!(Text::unquote(&text.to_string()), Some(text));
    assert_eq!(Text::unquote("\"a\"b\""), None);
    assert_eq!(Text::unquote("\"\\u{110000}\""), None);
}

#[test]
fn lists_and_tabs_show_their_items_and_the_selected_one() {
    let items = vec![part(2, Kind::ListItem { selected: false }, "Red", Vec::new()), part(2, Kind::ListItem { selected: true }, "Green", Vec::new())];
    let tabs = vec![part(3, Kind::TabItem { selected: true }, "General", Vec::new())];
    let inside = vec![part(1, Kind::Label, "Color", Vec::new()), part(2, Kind::ListBox, "", items), part(3, Kind::Tab, "", tabs)];
    let scene = Scene::new(vec![part(0, Kind::Window, "", inside)]);
    assert_eq!(scene.to_string(), "window \"\" #0\n  text \"Color\" #1\n  listbox \"Color\" #2\n    listitem \"Red\" #2\n    listitem \"Green\" #2 [selected]\n  tabcontrol \"\" #3\n    tab \"General\" #3 [selected]\n");
}
