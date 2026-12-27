//! メニューの行の並べ方の性質の試験。

use proptest::prelude::*;
use sake_geom::{Point, Rect};

use super::{Strip, justify, layout, on_screen};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 項目は幅を保って順に並び、行の高さは最後の項目の下に届く。
    #[test]
    fn items_keep_their_widths(widths in prop::collection::vec(1i32..50, 0..16)) {
        let row = layout(&widths, Strip { at: Point { x: 4, y: 4 }, right: 200, item_height: 18 }).unwrap();
        let laid: Vec<i32> = row.items.iter().map(|item| item.right.saturating_sub(item.left)).collect();
        prop_assert_eq!(&laid, &widths);
        for item in &row.items {
            prop_assert!(item.bottom.saturating_sub(item.top) == 18 && item.bottom <= row.height.saturating_add(4));
        }
    }

    /// 右寄せは幅と上下を変えず、最後の項目を右の端に詰める。
    #[test]
    fn justifying_keeps_sizes(widths in prop::collection::vec(1i32..30, 1..5)) {
        let row = layout(&widths, Strip { at: Point { x: 0, y: 0 }, right: 400, item_height: 18 }).unwrap();
        let mut items = row.items.clone();
        justify(&mut items, 390);
        prop_assert_eq!(items.last().map(|item| item.right), Some(390));
        for (before, after) in row.items.iter().zip(&items) {
            prop_assert_eq!((before.top, before.bottom, before.right.saturating_sub(before.left)), (after.top, after.bottom, after.right.saturating_sub(after.left)));
        }
    }

    /// 画面の座標は左上の分だけ動く。
    #[test]
    fn an_item_moves_with_its_window(x in -1000i32..1000, y in -1000i32..1000) {
        let moved = on_screen(Rect { left: 1, top: 2, right: 3, bottom: 4 }, Point { x, y });
        prop_assert_eq!(moved, Rect { left: x.saturating_add(1), top: y.saturating_add(2), right: x.saturating_add(3), bottom: y.saturating_add(4) });
    }
}
