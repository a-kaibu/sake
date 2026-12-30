use proptest::prelude::*;

use super::{Cursor, Found, Keyed, Replied, Scan, chosen, key_answered, key_down, matched, replied, scan, typed_space};
use crate::listview::act::{Act, Todo};
use crate::listview::keys::Held;
use crate::listview::notice::Note;
use crate::listview::rows::Row;
use crate::listview::state::ListView;
use crate::listview::{FOCUSED, SELECTED};

fn list(count: usize, focus: usize) -> ListView {
    let mut rows = Row::blank(count);
    for (at, row) in rows.iter_mut().enumerate() {
        row.state = if at == focus { FOCUSED | SELECTED } else { 0 };
    }
    ListView { rows, top: Some(0), line: 17, ..ListView::default() }
}

const PLAIN: Held = Held { shift: false, control: false };

proptest! {
    #[test]
    fn a_key_is_told_to_the_parent_before_it_acts(vk in 0u32..256, count in 0usize..4) {
        let mut list = list(count, 0);
        let todos = key_down(&mut list, vk, PLAIN);
        prop_assert_eq!(&todos, &[Todo::Notify { note: Note::Key(vk), answer: true }, Todo::Then(Act::Pressed { vk, held: PLAIN })]);
        let after = key_answered(&mut list, Keyed { vk, held: PLAIN, taken: true, height: 100 });
        prop_assert!(after.is_empty());
    }

    #[test]
    fn return_activates_a_list_with_items(count in 0usize..4) {
        let mut list = list(count, 0);
        let todos = key_answered(&mut list, Keyed { vk: 0x0D, held: PLAIN, taken: false, height: 100 });
        prop_assert_eq!(todos.len(), if count == 0 { 0 } else { 2 });
    }

    #[test]
    fn a_navigation_key_moves_the_focus_and_forgets_the_typed_text(count in 2usize..5) {
        let mut list = list(count, 0);
        let todos = key_answered(&mut list, Keyed { vk: 0x28, held: PLAIN, taken: false, height: 100 });
        prop_assert!(!todos.is_empty());
        prop_assert!(list.search.query().needle.is_empty());
    }

    #[test]
    fn a_typed_space_selects_the_focused_item(count in 1usize..4, control in any::<bool>()) {
        let mut list = list(count, 0);
        list.rows[0].state = FOCUSED;
        let todos = typed_space(&mut list, control);
        prop_assert_eq!(todos.is_empty(), control);
    }

    #[test]
    fn a_found_item_becomes_the_focus(count in 2usize..5, item in 1u32..2) {
        let mut list = list(count, 0);
        let todos = chosen(&mut list, Found { item, height: 100 });
        prop_assert!(!todos.is_empty());
    }

    #[test]
    fn an_answer_names_an_item_or_leaves_the_search(count in 1usize..5, answer in 0u32..8) {
        let list = list(count, 0);
        let expected = if usize::try_from(answer).is_ok_and(|answer| answer < count) { Replied::Choose(answer) } else { Replied::Nothing };
        prop_assert_eq!(replied(&list, answer), Some(expected));
        prop_assert_eq!(replied(&list, u32::MAX), Some(Replied::Search { focus: 0 }));
    }

    #[test]
    fn a_scan_stops_at_a_match_or_a_missing_text(count in 1usize..5, missing in 0usize..5) {
        let mut list = list(count, 0);
        for (at, row) in list.rows.iter_mut().enumerate() {
            row.cells = vec![(at != missing).then(|| vec![u16::from(b'x')])];
        }
        let found = scan(&list, Cursor { rank: 0, focus: 0 });
        match found {
            Some(Scan::Ask { item, .. }) => prop_assert_eq!(usize::try_from(item).ok(), Some(missing)),
            Some(Scan::Found(_) | Scan::Missed) => {}
            None => prop_assert!(false),
        }
        let none = matched(&list, Cursor { rank: 0, focus: 0 }, &[]);
        prop_assert!(none.is_some());
    }
}
