use proptest::prelude::*;

use super::{Move, asked, commit, released, start};
use crate::listview::{Change, FOCUSED, Plan, SELECTED};
use crate::listview::rows::Row;

fn rows(count: usize) -> Vec<Row> {
    (0..count).map(|_| Row { cells: Vec::new(), state: 0, param: 0 }).collect()
}

fn plan(item: u32, release: Option<u32>) -> Plan {
    let change = |item| Change { item, mask: FOCUSED | SELECTED, bits: FOCUSED | SELECTED };
    Plan { target: change(item), release: release.map(change) }
}

proptest! {
    #[test]
    fn a_plan_for_a_missing_row_does_nothing(count in 0usize..4, item in 0u32..8, counts in any::<bool>()) {
        let moves = start(&rows(count), plan(item, None), counts);
        prop_assert_eq!(moves.is_empty(), usize::try_from(item).is_ok_and(|item| item >= count));
    }

    #[test]
    fn a_refused_call_fails_only_when_it_counts(answer in 1u32.., counts in any::<bool>()) {
        prop_assert_eq!(asked(plan(0, None), counts, answer), if counts { vec![Move::Fail] } else { Vec::new() });
    }

    #[test]
    fn a_release_is_asked_first(counts in any::<bool>(), release in 1u32..4) {
        let plan = plan(0, Some(release));
        let moves = asked(plan, counts, 0);
        prop_assert_eq!(moves.first().copied(), plan.release.map(Move::Changing));
        prop_assert_eq!(moves.last(), Some(&Move::Released { plan, counts }));
    }

    #[test]
    fn a_refused_release_keeps_the_focus(answer in 1u32.., release in 1u32..4) {
        let plan = plan(0, Some(release));
        prop_assert_eq!(released(plan, answer), vec![Move::Commit { apply: plan.target.without_focus(), told: plan.target }]);
        prop_assert_eq!(released(plan, 0).len(), 2);
    }

    #[test]
    fn a_commit_reports_only_a_difference(item in 0u32..4, state in 0u32..4, mark in proptest::option::of(0u32..4)) {
        let mut rows = rows(4);
        let mut kept = mark;
        let change = Change { item, mask: FOCUSED | SELECTED, bits: state };
        let was = commit(&mut rows, &mut kept, change, change);
        prop_assert_eq!(was, (state != 0).then_some(0));
        prop_assert_eq!(kept, if state & FOCUSED != 0 { mark.or(Some(item)) } else { mark });
        prop_assert_eq!(commit(&mut rows, &mut kept, change, change), None);
    }
}
