//! 乱数で作った呼び出しの列を当てる性質。

use proptest::prelude::*;
use sake_geom::Point;

use super::super::flow::{Action, Flow, Fold};
use super::super::keys::Stroke;
use super::super::metrics::Client;
use super::super::order::Side;
use super::super::scroll::Scroll;
use super::super::paint::{Channels, Draw, Ink, Look, mixed};
use super::super::{After, EXPANDED, ItemId, SELECTED, Tree};
use super::{CLIENT, content, run};

/// 深さ優先の再帰で数える行。
fn walk(tree: &Tree, items: &[ItemId], rows: &mut Vec<ItemId>) {
    for item in items {
        rows.push(*item);
        let node = tree.node(*item).expect("在る項目");
        if node.state() & EXPANDED != 0 {
            walk(tree, node.children(), rows);
        }
    }
}

/// 親子、選び、番号の数が合うこと。
fn consistent(tree: &Tree) -> Result<(), TestCaseError> {
    let mut expected = Vec::new();
    walk(tree, tree.roots(), &mut expected);
    prop_assert_eq!(&tree.rows(), &expected);
    let all: Vec<ItemId> = tree.roots().iter().flat_map(|root| tree.postorder(*root)).collect();
    let total = all.len();
    prop_assert_eq!(total, tree.count());
    for item in all {
        let node = tree.node(item).expect("在る項目");
        for child in node.children() {
            prop_assert_eq!(tree.node(*child).and_then(super::super::Node::parent), Some(item));
        }
        let selected = node.state() & SELECTED != 0;
        prop_assert_eq!(selected, tree.caret() == Some(item));
    }
    let aimed = tree.drop_target().is_none_or(|item| tree.node(item).is_some());
    prop_assert!(aimed);
    if let Some(caret) = tree.caret() {
        prop_assert!(tree.node(caret).is_some());
    }
    Ok(())
}

#[derive(Debug, Clone)]
enum Call {
    Insert(u8, u8),
    Fold(u8, bool, bool),
    Reset(u8),
    Select(u8),
    Delete(u8),
    Ensure(u8),
    Key(u8, bool),
    Sort(u8),
    OpenAll(u8),
    Aim(u8),
    Size(i32, i32),
    Scroll(u8, bool),
    Return,
}

fn call() -> impl Strategy<Value = Call> {
    prop_oneof![
        (any::<u8>(), any::<u8>()).prop_map(|(a, b)| Call::Insert(a, b)),
        (any::<u8>(), any::<bool>(), any::<bool>()).prop_map(|(a, b, c)| Call::Fold(a, b, c)),
        any::<u8>().prop_map(Call::Reset),
        any::<u8>().prop_map(Call::Select),
        any::<u8>().prop_map(Call::Delete),
        any::<u8>().prop_map(Call::Ensure),
        (0x08_u8..0x70, any::<bool>()).prop_map(|(a, b)| Call::Key(a, b)),
        any::<u8>().prop_map(Call::Sort),
        any::<u8>().prop_map(Call::OpenAll),
        any::<u8>().prop_map(Call::Aim),
        (-5..60_i32, -5..60_i32).prop_map(|(a, b)| Call::Size(a, b)),
        (any::<u8>(), any::<bool>()).prop_map(|(a, b)| Call::Scroll(a, b)),
        Just(Call::Return),
    ]
}

/// 番号 `pick` で今ある項目の一つを選ぶ。
fn some(tree: &Tree, pick: u8) -> Option<ItemId> {
    let all: Vec<ItemId> = tree.roots().iter().flat_map(|root| tree.postorder(*root)).collect();
    usize::from(pick).checked_rem(all.len()).and_then(|at| all.get(at).copied())
}

fn apply(tree: &mut Tree, call: &Call) {
    let flow: Option<Result<Flow, _>> = match *call {
        Call::Insert(parent, place) => {
            let parent = if parent & 1 == 0 { None } else { some(tree, parent >> 1) };
            let after = match place % 3 {
                0 => After::First,
                1 => After::Last,
                _ => After::Sorted,
            };
            tree.insert(parent, after, content("x", u64::from(place))).expect("足せる");
            return;
        }
        Call::Fold(at, open, keyed) => {
            let action = if keyed { Action::Keyboard } else { Action::Message };
            some(tree, at).map(|item| tree.fold(item, if open { Fold::Expand } else { Fold::Collapse }, action))
        }
        Call::Reset(at) => some(tree, at).map(|item| tree.reset(item)),
        Call::Select(at) => Some(tree.select(some(tree, at), Action::Message)),
        Call::Delete(at) => Some(tree.delete(some(tree, at))),
        Call::Ensure(at) => some(tree, at).map(|item| tree.ensure(item)),
        Call::Key(key, control) => Some(tree.key(Stroke { key: u32::from(key), control }, CLIENT)),
        Call::Sort(at) => {
            let parent = some(tree, at);
            tree.sort(parent).expect("英数字の名前は並べられる");
            return;
        }
        Call::OpenAll(at) => some(tree, at).map(|item| tree.open_all(item)),
        Call::Aim(at) => {
            tree.aim(some(tree, at));
            return;
        }
        Call::Size(indent, height) => {
            tree.metrics.set_indent(indent);
            tree.metrics.set_height(height);
            if let Some(content) = some(tree, 0).and_then(|item| tree.content_mut(item)) {
                content.image = indent;
            }
            return;
        }
        Call::Scroll(row, down) => {
            tree.scroll_to(usize::from(row), CLIENT);
            tree.scroll(if down { Scroll::LineDown } else { Scroll::LineUp }, CLIENT);
            return;
        }
        Call::Return => Some(Ok(Tree::entered())),
    };
    if let Some(Ok(flow)) = flow {
        run(tree, flow, |_| false);
    }
}

proptest! {

    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn random_operations_keep_the_tree_consistent(calls in proptest::collection::vec(call(), 0..60)) {
        let mut tree = Tree::default();
        for call in &calls {
            apply(&mut tree, call);
            consistent(&tree)?;
        }
    }

    #[test]
    fn rows_match_the_recursive_walk(calls in proptest::collection::vec(call(), 0..40)) {
        let mut tree = Tree::default();
        for call in &calls {
            apply(&mut tree, call);
        }
        let mut expected = Vec::new();
        walk(&tree, tree.roots(), &mut expected);
        prop_assert_eq!(tree.rows(), expected);
    }

    #[test]
    fn scrolling_keeps_the_row_in_view(calls in proptest::collection::vec(call(), 0..40), pick in any::<u8>(), height in 0..200_i32) {
        let mut tree = Tree::default();
        for call in &calls {
            apply(&mut tree, call);
        }
        let client = Client { width: 100, height };
        if let Some(item) = some(&tree, pick) {
            tree.reveal(item, client);
            let rows = tree.rows();
            if let Some(row) = rows.iter().position(|other| *other == item) {
                let top = rows.iter().position(|other| Some(*other) == tree.first_visible()).expect("一番上の行");
                let page = tree.page(client).max(1);
                prop_assert!(top <= row);
                let within = row < top.saturating_add(page) || tree.page(client) == 0;
                prop_assert!(within);
            }
        }
    }

    #[test]
    fn painting_covers_the_visible_rows(calls in proptest::collection::vec(call(), 0..40), height in 0..200_i32, lines in any::<bool>(), focused in any::<bool>(), show_selection in any::<bool>()) {
        let mut tree = Tree::default();
        for call in &calls {
            apply(&mut tree, call);
        }
        let client = Client { width: 200, height };
        let look = Look { client, lines, show_selection, focused, tall: 15 };
        if let Ok(draws) = tree.paint(look) {
            let grounded = draws.iter().filter(|draw| matches!(draw, Draw::Fill(rect, Ink::Window) if rect.left == 0)).count();
            let labelled: Vec<ItemId> = draws.iter().filter_map(|draw| match draw {
                Draw::Label { item, .. } => Some(*item),
                Draw::Fill(..) | Draw::Focus { .. } | Draw::Picture { .. } => None,
            }).collect();
            let mut seen = Vec::new();
            let mut top = 0;
            for item in tree.rows().into_iter().skip(tree.top()) {
                if top >= height {
                    break;
                }
                seen.push(item);
                top = top.saturating_add(tree.metrics.height);
            }
            prop_assert_eq!(grounded, seen.len());
            prop_assert_eq!(labelled, seen);
        }
    }

    #[test]
    fn layout_agrees_with_the_tree(calls in proptest::collection::vec(call(), 0..40), pick in any::<u8>(), x in -20..220_i32, y in -20..120_i32) {
        let mut tree = Tree::default();
        for call in &calls {
            apply(&mut tree, call);
        }
        if let Some(item) = some(&tree, pick) {
            prop_assert_eq!(tree.level(item), tree.ancestors(item).len());
            prop_assert_eq!(tree.text_width(item), 30);
            let heir = tree.heir(item);
            prop_assert!(heir.is_none_or(|heir| heir != item && !tree.ancestors(heir).contains(&item)));
            let left = tree.text_left(item);
            let shown = tree.rows().contains(&item);
            prop_assert_eq!(tree.row_rect(item, CLIENT).is_some(), shown);
            if let Some(text) = tree.text_rect(item, 30) {
                prop_assert_eq!((text.left, text.right), (left, left.saturating_add(30)));
            }
            if let Some(next) = tree.sibling(item, Side::Next) {
                prop_assert_eq!(tree.sibling(next, Side::Previous), Some(item));
            }
        }
        if let Some(found) = tree.hit(Point { x, y }, CLIENT, |_| 30) {
            let inside = (0..=CLIENT.width).contains(&x) && (0..=CLIENT.height).contains(&y);
            prop_assert_eq!(found.item.is_some(), inside);
        }
    }
}

proptest! {
    #[test]
    fn mixing_twice_restores_the_colour(one in any::<[u8; 3]>(), other in any::<[u8; 3]>()) {
        let once = mixed(Channels { one, other });
        prop_assert_eq!(mixed(Channels { one: once, other }), one);
    }
}
