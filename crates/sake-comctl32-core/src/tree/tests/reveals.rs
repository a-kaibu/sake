//! 開いた後の送り。

use super::super::metrics::Client;
use super::super::{EXPANDED, ItemId};
use super::filled;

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
