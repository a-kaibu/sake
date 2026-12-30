use proptest::prelude::*;

use super::{Header, ITEM_WORDS, Item, Prepaint, custom_draw, display_notice, drag_notice, handle, key_notice, plain_notice, tree_notice};
use crate::tree::ItemId;
use sake_geom::Point;

proptest! {
    #[test]
    fn items_round_trip(words in any::<[u32; ITEM_WORDS]>(), item in any::<u32>()) {
        prop_assert_eq!(Item::from_words(words).words(), words);
        prop_assert_eq!(handle(Some(ItemId(item))), item);
        prop_assert_eq!(handle(None), 0);
    }

    #[test]
    fn notifications_have_the_documented_size(from in any::<u32>(), code in any::<u32>(), key in any::<u16>()) {
        let header = Header { from, id: 7, code };
        let item = Item::default();
        prop_assert_eq!(tree_notice(header, 1, None, Some(item)).len(), 104);
        prop_assert_eq!(display_notice(header, item).len(), 52);
        prop_assert_eq!(key_notice(header, key).len(), 18);
        prop_assert_eq!(plain_notice(header).len(), 12);
        let dragged = drag_notice(header, item, Point { x: 45, y: 8 });
        prop_assert_eq!(dragged.len(), 104);
        let prepaint = Prepaint { dc: from, width: 123, height: 100 };
        prop_assert_eq!(custom_draw(header, prepaint).len(), 60);
    }
}
