use proptest::prelude::*;

use super::*;
use crate::listview::keys::testing::{run, states};
use crate::listview::keys::Listing;
use crate::listview::scroll::View;
use crate::listview::SELECTED;

fn letter() -> impl Strategy<Value = u16> {
    0x21u16..0x80
}

fn typed(unit: u16, time: u32) -> Typed {
    Typed { unit, time, double_click: 500, control: false }
}

fn queried(outcome: Outcome) -> Query {
    match outcome {
        Outcome::Search(query) => query,
        Outcome::Nothing | Outcome::Space => Query { typed: Vec::new(), needle: Vec::new(), after: false },
    }
}

proptest! {
    #[test]
    fn a_run_of_one_letter_looks_after_the_focus(unit in letter(), other in letter(), length in 1usize..6, time in any::<u32>()) {
        prop_assume!(unit != other);
        let mut search = Search::default();
        let mut query = queried(search.typed(typed(unit, time)));
        for _ in 1..length {
            query = queried(search.typed(typed(unit, time)));
        }
        prop_assert_eq!(query, Query { typed: vec![unit; length], needle: vec![unit], after: true });
        let mixed = queried(search.typed(typed(other, time)));
        let mut all = vec![unit; length];
        all.push(other);
        prop_assert_eq!(mixed, Query { typed: all.clone(), needle: all, after: false });
    }

    #[test]
    fn a_late_letter_starts_over(first in letter(), second in letter(), time in any::<u32>(), wait in 0u32..3000) {
        let mut search = Search::default();
        let _ = search.typed(typed(first, time));
        let query = queried(search.typed(typed(second, time.wrapping_add(wait))));
        let kept = if wait > 1000 { vec![second] } else { vec![first, second] };
        prop_assert_eq!(query.typed, kept);
    }

    #[test]
    fn control_and_low_letters_clear_the_search(first in letter(), low in 0u16..0x20, high in letter(), next in letter()) {
        for cleared in [typed(low, 0), Typed { control: true, ..typed(high, 0) }] {
            let mut search = Search::default();
            let _ = search.typed(typed(first, 0));
            prop_assert_eq!(search.typed(cleared), Outcome::Nothing);
            prop_assert_eq!(queried(search.typed(typed(next, 0))).typed, vec![next]);
        }
        let mut search = Search::default();
        let _ = search.typed(typed(first, 0));
        prop_assert_eq!(search.typed(Typed { control: true, ..typed(SPACE, 0) }), Outcome::Space);
        prop_assert_eq!(search.typed(typed(SPACE, 0)), Outcome::Space);
        let _ = search.typed(typed(first, 0));
        prop_assert_eq!(queried(search.typed(typed(SPACE, 0))).typed, vec![first, SPACE]);
    }

    #[test]
    fn a_reset_search_starts_over(first in letter(), next in letter()) {
        let mut search = Search::default();
        let _ = search.typed(typed(first, 0));
        search.reset();
        prop_assert_eq!(queried(search.typed(typed(next, 0))).typed, vec![next]);
    }

    #[test]
    fn the_order_visits_every_item_once(count in 1u32..40, focus in 0u32..40, after in any::<bool>()) {
        prop_assume!(focus < count);
        let order = order(From { count, focus }, after);
        let start = if after { focus.wrapping_add(1).checked_rem(count).unwrap() } else { focus };
        prop_assert_eq!(order.first().copied(), Some(start));
        let mut sorted = order;
        sorted.sort_unstable();
        prop_assert_eq!(sorted, (0..count).collect::<Vec<_>>());
    }

    #[test]
    fn a_prefix_matches_without_case(text in proptest::collection::vec(letter(), 0..8), length in 0usize..8) {
        let needle: Vec<u16> = text.iter().take(length).map(|&unit| upper(unit)).collect();
        prop_assert!(starts(&text, &needle));
        let mut longer = text.clone();
        longer.push(0x7E);
        prop_assert!(!starts(&text, &longer));
    }

    #[test]
    fn going_to_an_item_selects_only_it((states, single) in states(), pick in any::<prop::sample::Index>()) {
        let to = u32::try_from(pick.index(states.len())).unwrap();
        let listing = Listing { states: &states, mark: None, single, view: View::default() };
        let after = run(&states, single, &go(listing, to).phases);
        let chosen: Vec<u32> = (0u32..).zip(&after).filter(|&(_, &state)| state & SELECTED != 0).map(|(item, _)| item).collect();
        prop_assert_eq!(chosen, vec![to]);
        prop_assert_eq!(next(&after, None, FOCUSED), Some(to));
    }
}
