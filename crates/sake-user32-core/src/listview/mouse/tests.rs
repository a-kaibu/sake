use proptest::prelude::*;

use super::*;
use crate::listview::scroll::View;
use sake_geom::Point;
use crate::listview::keys::testing::{marked, run, states};

/// 一覧と、起点と押す項目の番号。
fn listing() -> impl Strategy<Value = (Vec<u32>, u32, u32, bool)> {
    (states(), any::<prop::sample::Index>(), any::<prop::sample::Index>()).prop_map(|((states, single), mark, item)| {
        let count = states.len();
        (states, u32::try_from(mark.index(count)).unwrap(), u32::try_from(item.index(count)).unwrap(), single)
    })
}

fn clicked() -> impl Strategy<Value = (Button, bool, bool, bool, bool, bool)> {
    (prop_oneof![Just(Button::Left), Just(Button::Right)], any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>())
}

proptest! {
    #[test]
    fn a_click_keeps_one_focus_and_single_selection((states, mark, item, single) in listing(), (button, double, shift, control, focused, on_item) in clicked()) {
        let clicked = Clicked { item: on_item.then_some(item), button, double, held: Held { shift, control }, focused };
        let listing = Listing { states: &states, mark: Some(mark), single, view: View::default() };
        if let Some(found) = click(listing, clicked) {
            let states = run(&run(&states, single, &found.before), single, &found.after);
            prop_assert!(marked(&states, FOCUSED).len() <= 1);
            prop_assert!(!single || marked(&states, SELECTED).len() <= 1);
        }
    }

    #[test]
    fn a_plain_left_click_selects_only_the_item((states, mark, item, single) in listing()) {
        let clicked = Clicked { item: Some(item), button: Button::Left, double: false, held: Held { shift: false, control: false }, focused: true };
        let listing = Listing { states: &states, mark: Some(mark), single, view: View::default() };
        let found = click(listing, clicked).unwrap();
        prop_assert!(found.waits);
        prop_assert_eq!(found.mark, Some(item));
        let states = run(&run(&states, single, &found.before), single, &found.after);
        let at = usize::try_from(item).unwrap();
        prop_assert_eq!(marked(&states, FOCUSED), vec![at]);
        prop_assert_eq!(marked(&states, SELECTED), vec![at]);
    }

    #[test]
    fn a_drag_keeps_one_focus_on_the_pressed_item((states, mark, item, single) in listing(), (button, double, shift, control, focused, _on_item) in clicked()) {
        let clicked = Clicked { item: Some(item), button, double, held: Held { shift, control }, focused };
        let listing = Listing { states: &states, mark: Some(mark), single, view: View::default() };
        if let Some(found) = click(listing, clicked)
            && let Some(drag) = found.drag
        {
            let states = run(&run(&states, single, &found.before), single, &drag);
            let at = usize::try_from(item).unwrap();
            prop_assert_eq!(marked(&states, FOCUSED), vec![at]);
            prop_assert!(marked(&states, SELECTED).contains(&at));
        }
    }

    #[test]
    fn the_message_words_name_the_point_and_keys(x in any::<i16>(), y in any::<i16>(), shift in any::<bool>(), control in any::<bool>()) {
        let [a, b] = x.to_le_bytes();
        let [c, d] = y.to_le_bytes();
        prop_assert_eq!(position(u32::from_le_bytes([a, b, c, d])), Point { x, y });
        let wparam = u32::from(shift) << 2 | u32::from(control) << 3;
        let held = keys_held(wparam);
        prop_assert_eq!((held.shift, held.control), (shift, control));
        prop_assert_eq!(key_flags(held), if shift { 4u32 } else { 0 }.saturating_add(if control { 2 } else { 0 }));
    }

    #[test]
    fn only_rows_past_the_page_are_partly_seen(item in 0u32..64, top in 0u32..32, page in 0u32..32) {
        let view = View { top, page, row: 16, head: 0 };
        prop_assert_eq!(partly_seen(item, view), item >= top.saturating_add(page));
    }

    #[test]
    fn a_screen_point_is_the_corner_plus_the_position(left in any::<i32>(), top in any::<i32>(), x in any::<i16>(), y in any::<i16>()) {
        let screen = on_screen(Point { x: left, y: top }, Point { x, y });
        prop_assert_eq!((screen.x, screen.y), (left.saturating_add(x.into()), top.saturating_add(y.into())));
    }
}
