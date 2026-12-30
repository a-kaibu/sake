use proptest::prelude::*;

use super::*;
use crate::listview::scroll::View;
use crate::listview::keys::testing::{marked, run, states};

/// 一覧と起点。
fn listing() -> impl Strategy<Value = (Vec<u32>, Option<u32>, bool)> {
    (states(), any::<Option<prop::sample::Index>>()).prop_map(|((states, single), mark)| {
        let count = states.len();
        (states, mark.map(|at| u32::try_from(at.index(count)).unwrap()), single)
    })
}

fn held() -> impl Strategy<Value = Held> {
    (any::<bool>(), any::<bool>()).prop_map(|(shift, control)| Held { shift, control })
}

fn key() -> impl Strategy<Value = Key> {
    prop_oneof![Just(Key::Up), Just(Key::Down), Just(Key::Home), Just(Key::End), Just(Key::Side), Just(Key::Space), Just(Key::PageUp), Just(Key::PageDown)]
}

proptest! {
    #[test]
    fn each_control_space_swallows_one_character(presses in proptest::collection::vec((0u32..48, held()), 0..12)) {
        let mut swallow = Swallow::default();
        for &(vk, held) in &presses {
            swallow = swallow.pressed(vk, held);
        }
        let taken = core::iter::successors(swallow.taken(), |left| left.taken()).count();
        prop_assert_eq!(taken, presses.iter().filter(|&&(vk, held)| vk == 0x20 && held.control).count());
    }

    #[test]
    fn an_answered_key_swallows_one_character_once(vk in 0u32..48, held in held()) {
        let swallow = Swallow::default().pressed(vk, held).answered(vk, held);
        let taken = core::iter::successors(swallow.taken(), |left| left.taken()).count();
        prop_assert_eq!(taken, 1);
    }

    #[test]
    fn only_the_moving_keys_and_space_change_states(vk in 0u32..256) {
        let moving = [0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28].contains(&vk);
        prop_assert_eq!(Key::of(vk).is_some(), moving);
    }

    #[test]
    fn a_key_keeps_one_focus_and_single_selection((states, mark, single) in listing(), key in key(), held in held()) {
        let pressed = press(Listing { states: &states, mark, single, view: View::default() }, key, held);
        let after = run(&states, single, &pressed.phases);
        prop_assert!(marked(&after, FOCUSED).len() <= 1);
        if single {
            prop_assert!(marked(&after, SELECTED).len() <= 1);
        }
    }

    #[test]
    fn a_plain_move_selects_only_the_destination((states, mark, single) in listing(), key in key()) {
        let pressed = press(Listing { states: &states, mark, single, view: View::default() }, key, Held { shift: false, control: false });
        if key != Key::Space && !pressed.phases.is_empty() {
            let after = run(&states, single, &pressed.phases);
            let at = usize::try_from(pressed.mark.unwrap()).unwrap();
            prop_assert_eq!(marked(&after, SELECTED), vec![at]);
            prop_assert_eq!(marked(&after, FOCUSED), vec![at]);
        }
    }

    #[test]
    fn a_space_character_selects_the_focused_item((states, mark, single) in listing(), control in any::<bool>()) {
        let typed = typed_space(Listing { states: &states, mark, single, view: View::default() }, control);
        let after = run(&states, single, &typed.phases);
        prop_assert_eq!(typed.mark, mark);
        match marked(&states, FOCUSED).first() {
            Some(&at) if !control => {
                prop_assert!(marked(&after, SELECTED).contains(&at));
            }
            _ => prop_assert_eq!(after, states),
        }
    }

    #[test]
    fn a_shift_move_selects_the_range_from_the_mark((states, mark, _) in listing(), key in key()) {
        let pressed = press(Listing { states: &states, mark, single: false, view: View::default() }, key, Held { shift: true, control: false });
        if let Some(anchor) = mark
            && key != Key::Space
            && !pressed.phases.is_empty()
        {
            let after = run(&states, false, &pressed.phases);
            let to = marked(&after, FOCUSED);
            let anchor = usize::try_from(anchor).unwrap();
            let between: Vec<usize> = (anchor.min(to[0])..=anchor.max(to[0])).collect();
            prop_assert_eq!(marked(&after, SELECTED), between);
            prop_assert_eq!(pressed.mark, mark);
        }
    }

    #[test]
    fn a_released_select_clears_before_selecting(item in 0u32..8, refocus in any::<bool>()) {
        let then = Follow::Select { item, refocus, clear: true };
        prop_assert_eq!(released(then), vec![Phase::Clear, Phase::Follow(Follow::Select { item, refocus, clear: false })]);
        prop_assert_eq!(released(Follow::Focus(item)), vec![Phase::Follow(Follow::Focus(item))]);
    }

    #[test]
    fn a_marked_follow_sets_the_selection_and_then_the_focus((states, single) in states(), at in any::<prop::sample::Index>(), chosen in any::<bool>()) {
        let item = u32::try_from(at.index(states.len())).unwrap();
        let bits = if chosen { SELECTED } else { 0 };
        let plans = follow(&states, Follow::Marked { item, bits }, single).unwrap();
        prop_assert_eq!(plans.len(), 2);
        prop_assert_eq!(plans[0].target, Change { item, mask: SELECTED, bits });
        prop_assert_eq!(plans[1].target, Change { item, mask: FOCUSED, bits: FOCUSED });
    }

    #[test]
    fn a_taken_key_only_swallows_its_character(vk in 0u32..48, held in held(), taken in any::<bool>(), empty in any::<bool>()) {
        let after = notified(Swallow::default(), Notified { vk, held, taken, empty });
        if taken {
            prop_assert_eq!(after, After { swallow: Swallow::default().answered(vk, held), forget_typed: false, reaction: Reaction::Nothing });
        } else {
            prop_assert_eq!(after.swallow, Swallow::default());
            prop_assert_eq!(after.forget_typed, (0x21..=0x28).contains(&vk));
            let expected = if vk == 0x0D && !empty { Reaction::Activate } else { Key::of(vk).map_or(Reaction::Nothing, Reaction::Press) };
            prop_assert_eq!(after.reaction, expected);
        }
    }
}
