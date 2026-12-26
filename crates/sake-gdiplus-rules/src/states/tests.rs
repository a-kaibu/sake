use super::{Kind, Stack};
use proptest::prelude::*;

/// 積みの種類。
fn kinds() -> impl Strategy<Value = Kind> {
    prop_oneof![Just(Kind::Saved), Just(Kind::Contained)]
}

#[test]
fn a_saved_entry_does_not_answer_a_container_id() {
    let mut stack = Stack::default();
    stack.push(1, Kind::Saved, 'a');
    assert_eq!(stack.pop(1, Kind::Contained), None);
    assert_eq!(stack.depth(), 1);
    assert_eq!(stack.pop(1, Kind::Saved), Some('a'));
}

proptest! {
    #[test]
    fn a_pop_returns_what_was_pushed(below in prop::collection::vec(kinds(), 0..8), kind in kinds(), held: u32) {
        let mut stack = Stack::default();
        for (id, kind) in (0..).zip(below) {
            stack.push(id, kind, 0);
        }
        stack.push(100, kind, held);
        prop_assert_eq!(stack.pop(100, kind), Some(held));
    }

    #[test]
    fn a_pop_keeps_only_what_lies_below(pushed in prop::collection::vec(kinds(), 0..8), id in 0_u32..10, kind in kinds()) {
        let mut stack = Stack::default();
        for (at, kind) in (0..).zip(pushed.iter().copied()) {
            stack.push(at, kind, at);
        }
        let found = usize::try_from(id).ok().filter(|&at| pushed.get(at) == Some(&kind));
        prop_assert_eq!(stack.pop(id, kind), found.map(|_| id));
        prop_assert_eq!(stack.depth(), found.unwrap_or(pushed.len()));
    }
}
