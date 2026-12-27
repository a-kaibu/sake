use proptest::prelude::*;

use super::*;
use crate::listview::scroll::View;

/// 親が何も拒まないときの、手順を行った後の状態。
fn apply(states: &mut [u32], plans: Vec<super::super::Plan>) {
    for plan in plans {
        for change in plan.release.into_iter().chain([plan.target]) {
            let at = usize::try_from(change.item).unwrap();
            states[at] = change.applied(states[at]);
        }
    }
}

fn run(states: &[u32], single: bool, phases: &[Phase]) -> Vec<u32> {
    let mut after = states.to_vec();
    for &phase in phases {
        match phase {
            Phase::Change(target) => apply(&mut after, vec![super::super::Plan { target, release: None }]),
            Phase::Clear => {
                let plans = set_state(&after, Target::All, Wanted { mask: SELECTED, bits: 0 }, single).unwrap();
                apply(&mut after, plans);
            }
            Phase::Release { item, then } => {
                apply(&mut after, vec![super::super::Plan { target: Change { item, mask: FOCUSED, bits: 0 }, release: None }]);
                after = run(&after, single, &released(then));
            }
            Phase::Follow(then) => {
                let plans = follow(&after, then, single).unwrap();
                apply(&mut after, plans);
            }
        }
    }
    after
}

fn marked(states: &[u32], bit: u32) -> Vec<usize> {
    states.iter().enumerate().filter(|&(_, &state)| state & bit != 0).map(|(at, _)| at).collect()
}

/// フォーカスが一つ以下の一覧 (一つしか選べないなら選びも一つ以下)。
fn listing() -> impl Strategy<Value = (Vec<u32>, Option<u32>, bool)> {
    (proptest::collection::vec(any::<bool>(), 1..8), any::<Option<prop::sample::Index>>(), any::<Option<prop::sample::Index>>(), any::<bool>()).prop_map(|(selected, focus, mark, single)| {
        let count = selected.len();
        let focus = focus.map(|at| at.index(count));
        let mut left = true;
        let states = selected
            .iter()
            .enumerate()
            .map(|(at, &chosen)| {
                let chosen = chosen && (!single || core::mem::take(&mut left));
                let held = if focus == Some(at) { FOCUSED } else { 0 };
                held | if chosen { SELECTED } else { 0 }
            })
            .collect();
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
        let mut expected = 0;
        for (vk, held) in presses {
            swallow = swallow.pressed(vk, held);
            expected += u32::from(vk == 0x20 && held.control);
        }
        let mut taken = 0;
        while let Some(left) = swallow.taken() {
            swallow = left;
            taken += 1;
        }
        prop_assert_eq!(taken, expected);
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
}
