use proptest::prelude::*;
use sake_winapi::word::Word;

use super::{Header, Item, ItemLayout, Prepaint, custom_draw, display_notice, drag_notice, handle, key_notice, plain_notice, tree_notice};
use crate::tree::ItemId;
use sake_geom::Point;

fn widths() -> impl Strategy<Value = Word> {
    prop::sample::select(vec![Word::Narrow, Word::Wide])
}

proptest! {
    #[test]
    fn items_round_trip(word in widths(), fields in any::<[u32; 9]>(), param in any::<u64>(), item in any::<u32>()) {
        let layout = ItemLayout::of(word);
        prop_assert_eq!(layout.size, if word == Word::Wide { 56 } else { 40 });
        let [mask, state, state_mask, text, room, image, selected_image, children, handle_word] = fields;
        let param = if word == Word::Wide { param } else { u64::from(u32::try_from(param & 0xFFFF_FFFF).unwrap()) };
        let wanted = Item { mask, item: handle_word, state, state_mask, text, room, image, selected_image, children, param };
        let raw = display_notice(Header { from: 1, id: 2, code: 3, word }, wanted);
        let start = raw.len().saturating_sub(layout.size);
        prop_assert_eq!(layout.read(&raw[start..]), wanted);
        let mut patched = raw[start..].to_vec();
        layout.write_answers(&mut patched, Item { mask: 0, state: 0, image: 0, selected_image: 0, children: 0, param: 0, ..wanted });
        prop_assert_eq!(layout.read(&patched), Item { item: handle_word, text, room, state_mask, ..Item::default() });
        prop_assert_eq!(layout.children_address(item), item.wrapping_add(if word == Word::Wide { 44 } else { 32 }));
        prop_assert_eq!(handle(Some(ItemId(item))), item);
        prop_assert_eq!(handle(None), 0);
    }

    #[test]
    fn notifications_have_the_documented_size(word in widths(), from in any::<u32>(), code in any::<u32>(), key in any::<u16>()) {
        let header = Header { from, id: 7, code, word };
        let item = Item::default();
        let wide = word == Word::Wide;
        let sizes = if wide { [152, 80, 30, 24, 96] } else { [104, 52, 18, 12, 60] };
        let prepaint = Prepaint { dc: from, width: 123, height: 100 };
        let made = [tree_notice(header, 1, None, Some(item)).len(), display_notice(header, item).len(), key_notice(header, key).len(), plain_notice(header).len(), custom_draw(header, prepaint).len()];
        prop_assert_eq!(made, sizes);
        prop_assert_eq!(drag_notice(header, item, Point { x: 45, y: 8 }).len(), sizes[0]);
    }
}
