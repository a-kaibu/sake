use sake_geom::{Point, Rect};

use super::flow::{Action, Flow, Fold, Notice, Unmeasured};
use super::keys::Stroke;
use super::scroll::{Scroll, Wheel};
use super::metrics::{Client, dragged, hit};

mod model;
use super::{After, Content, Declared, EXPANDED, EXPANDEDONCE, ItemId, SELECTED, Text, Tree};

/// guest/treeview.c の木の見える所の大きさ (高さ 100、縦のスクロールバーを除いた幅)。
const CLIENT: Client = Client { width: 183, height: 100 };

fn content(name: &str, param: u32) -> Content {
    Content { text: Text::Held(name.as_bytes().to_vec()), image: 0, selected_image: 0, children: Declared::Counted, param, width: 30 }
}

/// guest/treeview.c の fill の木。項目の番号は lParam と同じ順に振られる。
fn filled() -> Tree {
    let mut tree = Tree::default();
    let rows = [(None, "cherry"), (None, "apple"), (None, "banana"), (Some(1), "date"), (Some(1), "elder"), (Some(1), "fig"), (Some(5), "grape"), (Some(3), "kiwi")];
    for (param, (parent, name)) in (1_u32..).zip(rows) {
        assert_eq!(tree.insert(parent.map(ItemId), After::Last, content(name, param)), Ok(ItemId(param)));
    }
    tree
}

/// 手順を知らせの列にする。`vetoed` の知らせには 1 を答える。
fn run(tree: &mut Tree, mut flow: Flow, vetoed: impl Fn(&Notice) -> bool) -> (Vec<Notice>, u32) {
    let mut told = Vec::new();
    let mut reply = 0;
    while let Some(notice) = flow.advance(tree, CLIENT, reply) {
        reply = u32::from(vetoed(&notice));
        told.push(notice);
    }
    (told, flow.answer())
}

fn quiet(tree: &mut Tree, flow: Result<Flow, Unmeasured>) -> (Vec<Notice>, u32) {
    run(tree, flow.expect("測った使い方"), |_| false)
}

fn state(tree: &Tree, item: u32) -> u32 {
    tree.node(ItemId(item)).expect("在る項目").state()
}

fn press(tree: &mut Tree, key: u32) -> (Vec<Notice>, u32) {
    let flow = tree.key(Stroke { key, control: false }, CLIENT);
    quiet(tree, flow)
}

#[test]
fn flows_follow_the_record() {
    let mut tree = filled();
    let cherry = ItemId(1);
    let flow = tree.fold(cherry, Fold::Expand, Action::Message);
    assert_eq!(quiet(&mut tree, flow), (vec![Notice::Expanding(cherry, Fold::Expand), Notice::Expanded(cherry, Fold::Expand)], 1));
    assert_eq!(state(&tree, 1), EXPANDED | EXPANDEDONCE);
    let flow = tree.fold(ItemId(2), Fold::Expand, Action::Message);
    assert_eq!(quiet(&mut tree, flow), (vec![], 0));
    let flow = tree.select(Some(ItemId(4)), Action::Message);
    let changing = Notice::Changing { new: Some(ItemId(4)), action: Action::Message };
    assert_eq!(quiet(&mut tree, flow), (vec![changing, Notice::Changed { old: None, action: Action::Message }], 1));
    // 一度開いた項目をメッセージで畳むと、知らせ無しで選びが移る。
    let flow = tree.fold(cherry, Fold::Collapse, Action::Message);
    assert_eq!(quiet(&mut tree, flow), (vec![], 1));
    assert_eq!((tree.caret(), state(&tree, 1), state(&tree, 4)), (Some(cherry), SELECTED | EXPANDEDONCE, 0));
    let flow = tree.fold(cherry, Fold::Expand, Action::Message);
    assert_eq!(quiet(&mut tree, flow), (vec![], 1));
    let flow = tree.reset(cherry);
    let gone = [4, 7, 5, 6].map(|item| Notice::Deleting(ItemId(item))).to_vec();
    assert_eq!(quiet(&mut tree, flow), (gone, 1));
    assert_eq!((state(&tree, 1), tree.count()), (SELECTED, 4));
    let flow = tree.select(None, Action::Message);
    assert_eq!(quiet(&mut tree, flow).1, 1);
    let flow = tree.select(Some(ItemId(2)), Action::Message);
    assert_eq!(run(&mut tree, flow.expect("測った使い方"), |_| true), (vec![Notice::Changing { new: Some(ItemId(2)), action: Action::Message }], 0));
    assert_eq!(tree.caret(), None);
    assert_eq!(tree.sort(Some(cherry)), Ok(false));
    assert_eq!(tree.sort(None), Ok(true));
    assert_eq!(tree.roots(), [ItemId(2), ItemId(3), ItemId(1)]);
    let flow = tree.ensure(ItemId(8));
    assert_eq!(quiet(&mut tree, flow), (vec![Notice::Expanding(ItemId(3), Fold::Expand), Notice::Expanded(ItemId(3), Fold::Expand)], 0));
    let flow = tree.select(Some(ItemId(3)), Action::Message);
    quiet(&mut tree, flow);
    let flow = tree.delete(Some(ItemId(3)));
    let told = vec![
        Notice::Deleting(ItemId(8)),
        Notice::Deleting(ItemId(3)),
        Notice::Changing { new: Some(cherry), action: Action::Message },
        Notice::Changed { old: None, action: Action::Message },
    ];
    assert_eq!(quiet(&mut tree, flow), (told, 1));
    let flow = tree.delete(None);
    assert_eq!(quiet(&mut tree, flow), (vec![Notice::Deleting(ItemId(2)), Notice::Deleting(cherry)], 1));
    assert_eq!((tree.count(), tree.caret(), tree.first_visible()), (0, None, None));
}

/// 押すキーと、その後の選びと一番上に見える項目。
const STROKES: [(u32, u32, u32); 7] = [(0x23, 3, 5), (0x24, 1, 1), (0x22, 6, 1), (0x22, 3, 5), (0x21, 5, 5), (0x08, 1, 1), (0x28, 4, 1)];

#[test]
fn keys_follow_the_record() {
    let mut tree = filled();
    // 選びの無い下、下、上、上の端、右で開き、右で子へ、左で親へ、左で畳み、左は何もしない。
    let moves = [(0x28, 1), (0x28, 2), (0x26, 1), (0x26, 1), (0x27, 1), (0x27, 4), (0x25, 1)];
    for (key, caret) in moves {
        press(&mut tree, key);
        assert_eq!(tree.caret(), Some(ItemId(caret)), "{key:#x}");
    }
    assert_eq!(press(&mut tree, 0x25).0, [Notice::Expanding(ItemId(1), Fold::Collapse), Notice::Expanded(ItemId(1), Fold::Collapse)]);
    assert_eq!(press(&mut tree, 0x25), (vec![], 0));
    press(&mut tree, 0x6B);
    press(&mut tree, 0x6D);
    assert_eq!(press(&mut tree, 0x6A).0.len(), 4);
    assert_eq!(state(&tree, 5), EXPANDED | EXPANDEDONCE);
    for (key, caret, top) in STROKES {
        press(&mut tree, key);
        assert_eq!((tree.caret(), tree.first_visible()), (Some(ItemId(caret)), Some(ItemId(top))), "{key:#x}");
    }
    let flow = tree.key(Stroke { key: 0x28, control: true }, CLIENT);
    quiet(&mut tree, flow);
    assert_eq!((tree.caret(), tree.first_visible()), (Some(ItemId(4)), Some(ItemId(4))));
    assert_eq!(press(&mut tree, 0x0D), (vec![Notice::Return], 0));
}

#[test]
fn insert_positions_follow_the_record() {
    let mut tree = filled();
    assert_eq!(tree.insert(None, After::First, content("zebra", 9)), Ok(ItemId(9)));
    assert_eq!(tree.insert(None, After::Sorted, content("bean", 10)), Ok(ItemId(10)));
    assert_eq!(tree.insert(None, After::Item(ItemId(2)), content("after", 11)), Ok(ItemId(11)));
    assert_eq!(tree.roots(), [10, 9, 1, 2, 11, 3].map(ItemId));
}

#[test]
fn edges_follow_the_record() {
    let mut tree = filled();
    let flow = tree.fold(ItemId(1), Fold::Collapse, Action::Message);
    assert_eq!(quiet(&mut tree, flow), (vec![], 0));
    press(&mut tree, 0x26);
    assert_eq!(tree.caret(), Some(ItemId(1)));
    let flow = tree.select(Some(ItemId(7)), Action::Message);
    let told = quiet(&mut tree, flow).0;
    let expanded = [1, 5].map(|item| [Notice::Expanding(ItemId(item), Fold::Expand), Notice::Expanded(ItemId(item), Fold::Expand)]).concat();
    assert_eq!(told.first(), Some(&Notice::Changing { new: Some(ItemId(7)), action: Action::Message }));
    assert_eq!(told.get(1..5), Some(expanded.as_slice()));
    assert_eq!(told.last(), Some(&Notice::Changed { old: Some(ItemId(1)), action: Action::Message }));
    // 次の兄弟の無い項目は親、親の無い項目は前の兄弟が受け継ぐ。
    assert_eq!(tree.heir(ItemId(7)), Some(ItemId(5)));
    assert_eq!(tree.heir(ItemId(3)), Some(ItemId(2)));
    assert_eq!(tree.heir(ItemId(2)), Some(ItemId(3)));
    let hollow = tree.insert(None, After::Last, Content { children: Declared::Yes, ..content("hollow", 9) }).expect("足せる");
    let flow = tree.fold(hollow, Fold::Expand, Action::Message);
    assert_eq!(quiet(&mut tree, flow), (vec![Notice::Expanding(hollow, Fold::Expand)], 0));
}

#[test]
fn removal_order_is_children_first() {
    let tree = filled();
    assert_eq!(tree.postorder(ItemId(1)), [4, 7, 5, 6, 1].map(ItemId));
}

#[test]
fn metrics_follow_the_record() {
    let mut tree = filled();
    assert_eq!((tree.metrics.indent, tree.metrics.height, tree.page(CLIENT)), (19, 18, 5));
    tree.metrics.set_indent(40);
    assert_eq!(tree.metrics.indent, 40);
    tree.metrics.set_indent(0);
    assert_eq!(tree.metrics.indent, 17);
    assert_eq!(tree.metrics.set_height(31), Some(18));
    assert_eq!(tree.metrics.set_height(-1), Some(30));
    assert_eq!(tree.metrics.height, 18);
}

#[test]
fn rectangles_and_hits_follow_the_record() {
    let mut tree = filled();
    tree.metrics.root_lines = true;
    tree.metrics.buttons = true;
    let flow = tree.fold(ItemId(1), Fold::Expand, Action::Message);
    quiet(&mut tree, flow);
    assert_eq!(tree.row_rect(ItemId(2), CLIENT), Some(Rect { left: 0, top: 72, right: 183, bottom: 90 }));
    assert_eq!(tree.text_rect(ItemId(4), 27), Some(Rect { left: 38, top: 18, right: 65, bottom: 36 }));
    assert_eq!(tree.row_rect(ItemId(7), CLIENT), None);
    let at = |x, y| tree.hit(Point { x, y }, CLIENT, |_| 37).expect("行の上");
    for (x, y, flags, item) in [
        (2, 8, hit::BUTTON, Some(1)),
        (2, 30, hit::INDENT, Some(4)),
        (25, 8, hit::LABEL, Some(1)),
        (25, 30, hit::INDENT, Some(4)),
        (100, 8, hit::RIGHT, Some(1)),
        (30, 95, hit::LABEL, Some(3)),
        (-1, 8, hit::TO_LEFT, None),
        (200, 8, hit::TO_RIGHT, None),
        (30, -1, hit::ABOVE, None),
        (30, 100, hit::LABEL, Some(3)),
        (30, 101, hit::BELOW, None),
    ] {
        let found = at(x, y);
        assert_eq!((found.flags, found.item), (flags, item.map(ItemId)), "{x},{y}");
    }
}

#[test]
fn sorting_orders_by_name() {
    let mut tree = Tree::default();
    for name in ["b2", "A", "b1"] {
        tree.insert(None, After::Last, content(name, 0)).expect("足せる");
    }
    assert_eq!(tree.sort(None), Ok(true));
    assert_eq!(tree.roots(), [ItemId(2), ItemId(3), ItemId(1)]);
}

proptest::proptest! {
    #[test]
    fn a_drag_leaves_the_square(x in -100..100_i32, y in -100..100_i32, dx in -20..20_i32, dy in -20..20_i32) {
        let down = Point { x, y };
        let at = Point { x: x.saturating_add(dx), y: y.saturating_add(dy) };
        proptest::prop_assert_eq!(dragged(down, at), !((-4..4).contains(&dx) && (-4..4).contains(&dy)));
    }
}

proptest::proptest! {
    #[test]
    fn scroll_requests_stay_in_range(steps in proptest::collection::vec((0..7_u8, 0..20_u16), 0..20), height in 0..200_i32) {
        let mut tree = filled();
        let client = Client { width: 183, height };
        for (code, row) in steps {
            let request = [Scroll::LineUp, Scroll::LineDown, Scroll::PageUp, Scroll::PageDown, Scroll::To(row), Scroll::First, Scroll::Last];
            if let Some(request) = request.get(usize::from(code)) {
                tree.scroll(*request, client);
            }
            proptest::prop_assert!(tree.top() <= tree.rows().len().saturating_sub(tree.page(client)));
        }
    }
}

proptest::proptest! {
    #[test]
    fn wheel_turns_add_up_to_whole_notches(deltas in proptest::collection::vec(-500..500_i16, 0..30)) {
        let mut wheel = Wheel::default();
        let mut lines = 0_i32;
        let mut turned = 0_i32;
        for delta in deltas {
            lines = lines.saturating_add(wheel.turn(delta));
            turned = turned.saturating_add(i32::from(delta));
            let left = turned.saturating_add(lines.saturating_mul(40));
            proptest::prop_assert!(left.abs() < 120);
        }
    }
}


/// guest/treemouse.golden の reveals: 行の高さ 18、高さ 40 (2 行) と 80 (4 行)。
#[test]
fn an_opened_item_shows_what_it_holds() {
    let page = |height| Client { width: 183, height };
    let mut tree = filled();
    tree.mark(ItemId(1), EXPANDED, true);
    tree.mark(ItemId(3), EXPANDED, true);
    tree.mark(ItemId(5), EXPANDED, true);
    assert!(tree.reveal_children(ItemId(3), page(80)));
    assert_eq!(tree.top(), 4);
    tree.scroll_to(0, page(40));
    assert!(!tree.reveal_children(ItemId(1), page(80)));
    tree.scroll_to(0, page(40));
    assert!(tree.reveal_children(ItemId(5), page(40)));
    assert_eq!(tree.top(), 2);
    tree.mark(ItemId(1), EXPANDED, false);
    tree.scroll_to(0, page(40));
    assert!(tree.reveal_children(ItemId(5), page(40)));
    assert_eq!(tree.top(), tree.rows().len() - 2);
}

proptest::proptest! {
    #[test]
    fn revealing_an_opened_item_keeps_a_visible_subtree_still(open in proptest::collection::vec(1..9_u32, 0..8), item in 1..9_u32, start in 0..10_usize, height in 1..200_i32) {
        let client = Client { width: 183, height };
        let mut tree = filled();
        for item in open {
            tree.mark(ItemId(item), EXPANDED, true);
        }
        tree.scroll_to(start, client);
        let rows = tree.rows();
        let page = tree.page(client).max(1);
        let item = ItemId(item);
        let last = rows.iter().position(|row| *row == item).map(|row| {
            let level = tree.level(item);
            row.saturating_add(rows.iter().skip(row.saturating_add(1)).take_while(|below| tree.level(**below) > level).count())
        });
        let before = tree.top();
        let moved = tree.reveal_children(item, client);
        proptest::prop_assert!(tree.top() < rows.len());
        proptest::prop_assert_eq!(moved, tree.top() != before);
        match last {
            Some(last) if (before..before.saturating_add(page)).contains(&last) => proptest::prop_assert_eq!(tree.top(), before),
            Some(last) => {
                let visible = (tree.top()..tree.top().saturating_add(page)).contains(&last);
                let pinned = rows.get(tree.top()) == Some(&item);
                proptest::prop_assert!(visible || pinned);
            }
            None => proptest::prop_assert_eq!(tree.top(), rows.len().saturating_sub(page)),
        }
    }
}
