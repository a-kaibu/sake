use super::rows;
use proptest::prelude::*;

use super::{Change, FOCUSED, Plan, SELECTED, Target, Wanted, count, delete, Differs, edited, held as only_held, inserted, next, set_state, Mask, style, mark_inserted, mark_deleted, Removed};

/// 親が全て許したときに、組の並びを状態に当てる。
fn run(states: &mut [u32], plans: &[Plan]) {
    for plan in plans {
        for change in plan.release.into_iter().chain([plan.target]) {
            if let Some(state) = states.get_mut(usize::try_from(change.item).unwrap_or(usize::MAX)) {
                *state = change.applied(*state);
            }
        }
    }
}

/// フォーカスは一つまで。
fn states() -> impl Strategy<Value = Vec<u32>> {
    (prop::collection::vec(any::<bool>(), 0..6), prop::option::of(0usize..6)).prop_map(|(selected, focus)| {
        selected.iter().enumerate().map(|(at, &on)| if on { SELECTED } else { 0 } | if focus == Some(at) { FOCUSED } else { 0 }).collect()
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_change_touches_only_its_bits(state in any::<u32>(), mask in any::<u32>(), bits in any::<u32>()) {
        let after = Change { item: 0, mask, bits }.applied(state);
        prop_assert_eq!(after & mask, bits & mask);
        prop_assert_eq!(after & !mask, state & !mask);
        prop_assert_eq!(Change { item: 0, mask, bits }.current(state), state & mask);
        prop_assert_eq!(Mask(mask).of(state), state & mask);
        let kept = Change { item: 0, mask, bits }.without_focus().applied(state);
        prop_assert_eq!(kept & FOCUSED, state & FOCUSED);
        prop_assert_eq!(kept & !FOCUSED, after & !FOCUSED);
    }

    #[test]
    fn a_plan_leaves_one_focus_and_respects_single_selection(mut held in states(), item in 0u32..6, all in any::<bool>(), mask in 0u32..4, bits in 0u32..4, single in any::<bool>()) {
        if single {
            let mut seen = false;
            for state in &mut held {
                if seen { *state &= !SELECTED; }
                seen |= *state & SELECTED != 0;
            }
        }
        let target = if all { Target::All } else { Target::One(item) };
        let before = held.clone();
        let Some(plans) = set_state(&held, target, Wanted { mask, bits }, single) else {
            let all_refused = bits & mask & FOCUSED != 0 || (mask == (FOCUSED | SELECTED) && bits & mask == 0);
            prop_assert!((all && all_refused) || (!all && usize::try_from(item).is_ok_and(|at| at >= before.len())));
            return Ok(());
        };
        run(&mut held, &plans);
        let selected = count(&held, SELECTED);
        let focused = count(&held, FOCUSED);
        prop_assert!(focused <= Some(1));
        prop_assert!(!single || selected <= Some(1));
        // 相手の項目は変える欄が渡した値になる (一つしか選べない一覧の全ての選びは何もしない)。
        for (at, (&was, &now)) in before.iter().zip(&held).enumerate() {
            let aimed = all || usize::try_from(item) == Ok(at);
            if aimed && !(all && single && bits & mask & SELECTED != 0) {
                prop_assert_eq!(now & mask, bits & mask);
            } else {
                prop_assert_eq!(now & !was, 0);
            }
        }
    }

    #[test]
    fn an_insert_deselects_first_on_a_single_selection(mut held in states(), bits in 0u32..4) {
        let mut seen = false;
        for state in &mut held {
            if seen { *state &= !SELECTED; }
            seen |= *state & SELECTED != 0;
        }
        held.push(0);
        let item = u32::try_from(held.len()).ok().and_then(|len| len.checked_sub(1)).unwrap_or(0);
        let Some(plans) = inserted(&held, item, Wanted { mask: 3, bits }, true) else {
            return Err(TestCaseError::fail("足せる"));
        };
        run(&mut held, &plans);
        prop_assert!(count(&held, SELECTED) <= Some(1));
        prop_assert!(count(&held, FOCUSED) <= Some(1));
        prop_assert_eq!(held.last().copied(), Some(bits));
    }

    #[test]
    fn a_delete_moves_the_focus_to_a_neighbour(mut held in states(), item in 0u32..6) {
        let Some(plans) = delete(&held, item) else {
            prop_assert!(usize::try_from(item).is_ok_and(|at| at >= held.len()));
            return Ok(());
        };
        let had = held.get(usize::try_from(item).unwrap_or(usize::MAX)).is_some_and(|state| state & FOCUSED != 0);
        run(&mut held, &plans);
        let at = usize::try_from(item).unwrap_or(usize::MAX);
        let lone = held.len() == 1;
        prop_assert!(held.get(at).is_some_and(|state| state & SELECTED == 0 && (lone || state & FOCUSED == 0)));
        let kept = count(&held, FOCUSED);
        // 移す先が無ければ知らせず、項目と一緒に消える。
        prop_assert!(!had || kept == Some(1));
    }

    #[test]
    fn only_focus_and_selection_are_held(mask in any::<u32>(), bits in any::<u32>()) {
        let wanted = Wanted { mask, bits };
        prop_assert_eq!(wanted.held(), mask < 4);
        prop_assert_eq!(only_held(mask), mask < 4);
        prop_assert_eq!(wanted.selects(), mask & SELECTED != 0 && bits & SELECTED != 0);
    }

    #[test]
    fn the_style_splits_into_selection_and_the_rest(all in any::<u32>()) {
        let split = style(all);
        prop_assert_eq!(split.single, all & 0x0004 != 0);
        prop_assert_eq!(split.rest, all & !0x000C);
    }

    #[test]
    fn an_edit_reports_text_always_and_the_value_only_when_it_differs(mask in 0u32..8, image in any::<bool>(), param in any::<bool>()) {
        let changed = edited(mask, Differs { image, param });
        prop_assert_eq!(changed & 1, mask & 1);
        prop_assert_eq!(changed & 2 != 0, image && mask & 2 != 0);
        prop_assert_eq!(changed & 4 != 0, param && mask & 4 != 0);
        prop_assert_eq!(changed & !7, 0);
    }

    #[test]
    fn next_item_is_the_first_match_after_the_start(held in states(), after in prop::option::of(0u32..7), bits in 0u32..4) {
        let found = next(&held, after, bits);
        let want = held.iter().enumerate().find(|&(at, state)| after.is_none_or(|from| u32::try_from(at).is_ok_and(|at| at > from)) && (bits == 0 || state & bits != 0));
        prop_assert_eq!(found, want.and_then(|(at, _)| u32::try_from(at).ok()));
        prop_assert_eq!(count(&held, bits), u32::try_from(held.iter().filter(|&&state| state & bits != 0).count()).ok());
    }

    #[test]
    fn the_mark_follows_its_item(mark in 0u32..100, at in 0u32..100) {
        prop_assert_eq!(mark_inserted(Some(mark), at), Some(if at <= mark { mark.saturating_add(1) } else { mark }));
        let kept = if at < mark { mark.saturating_sub(1) } else { mark };
        let removed = Removed { at, left: 50 };
        prop_assert_eq!(mark_deleted(Some(mark), removed), Some(kept.min(49)));
        prop_assert_eq!(mark_deleted(Some(mark), Removed { at, left: 0 }), None);
        prop_assert_eq!(mark_inserted(None, at), None);
        prop_assert_eq!(mark_deleted(None, Removed { at, left: 1 }), None);
    }
}

proptest! {
    #[test]
    fn a_fitted_text_is_the_start_of_the_text_and_ends_in_zero(text in proptest::collection::vec(any::<u16>(), 0..40), room in 0_usize..48) {
        let fitted = rows::fitted(&text, room);
        let Some(out) = fitted else {
            prop_assert_eq!(room, 0);
            return Ok(());
        };
        prop_assert!(out.len() <= room);
        prop_assert_eq!(out.last(), Some(&0));
        let kept = out.len().saturating_sub(1);
        prop_assert_eq!(out.get(..kept), text.get(..kept));
        prop_assert!(kept == text.len() || out.len() == room);
    }

    #[test]
    fn a_converted_text_ends_in_zero_only_when_it_fits(text in proptest::collection::vec(1_u8.., 0..40), room in 0_usize..48) {
        let out = rows::converted(&text, room);
        let expected: Vec<u8> = text.iter().copied().chain([0]).take(room).collect();
        prop_assert_eq!(out, Some(expected));
    }

    #[test]
    fn a_wide_buffer_has_two_bytes_a_unit(units: u32) {
        prop_assert_eq!(rows::wide_bytes(units).map(u64::from), (units <= u32::MAX / 2).then_some(u64::from(units) * 2));
    }

    #[test]
    fn cells_keep_what_was_set_last(sets in proptest::collection::vec((0_u32..6, proptest::option::of(proptest::collection::vec(any::<u16>(), 0..4))), 0..20), asked in 0_u32..8) {
        let mut row = rows::Row { cells: Vec::new(), state: 0, param: 0, image: 0 };
        for (subitem, text) in &sets {
            row.set_cell(*subitem, text.clone());
        }
        let last = sets.iter().rev().find(|(subitem, _)| *subitem == asked).and_then(|(_, text)| text.as_ref());
        prop_assert_eq!(row.cell(asked), last);
    }
}
