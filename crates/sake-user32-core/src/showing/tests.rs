//! 実機の記録 (guest/showhide.golden) の手と、どの並びでも成り立つ性質の試験。

use proptest::prelude::{Just, ProptestConfig, Strategy, prop_assert, prop_assert_eq, proptest};
use proptest::sample::subsequence;

use super::{Behind, Command, Desk, Plan, Told, plan};

/// 記録のウィンドウ: c は b が持つ。
fn owner(window: char) -> Option<char> {
    (window == 'c').then_some('b')
}

fn ran(order: &[char], visible: &[char], target: char, command: Command) -> Plan<char> {
    match plan(Desk { order, visible, active: Some('h'), ime_host: Some('h'), fresh: false }, target, command, owner) {
        Ok(plan) => plan,
        Err(unmeasured) => panic!("{unmeasured:?}"),
    }
}

fn told(window: char, behind: Behind<char>, flags: u32) -> Told<char> {
    Told { window, behind, flags }
}

#[test]
fn raising_a_hidden_window_tells_the_group_only_when_the_order_changes() {
    let moved = (
        ['a', 'c', 'b', 'h'],
        'b',
        [told('c', Behind::Foreign, 0x13), told('b', Behind::Window('c'), 0x53)],
        vec![told('c', Behind::Foreign, 0x181B), told('b', Behind::Window('c'), 0x1000_1853)],
    );
    let kept = (['c', 'b', 'a', 'h'], 'c', [told('c', Behind::Foreign, 0x53), told('b', Behind::Window('c'), 0x13)], vec![told('c', Behind::Foreign, 0x1000_1857)]);
    for (order, target, changing, changed) in [moved, kept] {
        let got = ran(&order, &['h'], target, Command::Raise);
        assert_eq!(got.raise, changed.len() > 1);
        assert_eq!((got.changing, got.changed, got.paint), (changing.to_vec(), changed, vec![target]));
    }
}

#[test]
fn raising_a_shown_window_repaints_what_it_uncovers() {
    let got = ran(&['c', 'b', 'a', 'h'], &['a', 'b', 'c', 'h'], 'a', Command::Raise);
    assert_eq!(got.changed, [told('a', Behind::Foreign, 0x1813)]);
    assert_eq!(got.paint, ['a']);
}

#[test]
fn hiding_and_showing_in_place_keep_the_order() {
    let hidden = ran(&['c', 'b', 'a', 'h'], &['c', 'h'], 'c', Command::Hide);
    assert_eq!(hidden.changed, [told('c', Behind::Unset, 0x1897)]);
    let owner_hidden = ran(&['c', 'b', 'a', 'h'], &['b', 'h'], 'b', Command::Hide);
    assert_eq!(owner_hidden.changed, [told('b', Behind::Unset, 0x2000_1897)]);
    let shown = ran(&['c', 'b', 'a', 'h'], &['h'], 'a', Command::NoActivate);
    assert_eq!(shown.changed, [told('a', Behind::Unset, 0x1000_1857)]);
    assert!(!shown.raise);
}

#[test]
fn hiding_the_active_window_activates_the_next_shown_one() {
    let order = ['a', 'h', 'c', 'b'];
    let got = match plan(Desk { order: &order, visible: &['a', 'h'], active: Some('a'), ime_host: Some('a'), fresh: false }, 'a', Command::Hide, owner) {
        Ok(got) => got,
        Err(unmeasured) => panic!("{unmeasured:?}"),
    };
    assert_eq!(got.changed, [told('a', Behind::Foreign, 0x2000_1887)]);
    let handoff = got.handoff.map(|handoff| (handoff.to, handoff.changing, handoff.changed));
    assert_eq!(handoff, Some(('h', vec![told('h', Behind::Foreign, 0x3)], vec![told('h', Behind::Foreign, 0x1803)])));
}

fn desks() -> impl Strategy<Value = (Vec<char>, Vec<char>, char)> {
    Just(vec!['a', 'b', 'c', 'd', 'h'])
        .prop_shuffle()
        .prop_flat_map(|order| (Just(order.clone()), subsequence(order.clone(), 0..=order.len()), proptest::sample::select(order)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// どの並びでも、知らせるのは持ち主の組だけで、知らせの要らない呼び出しは何も言わない。
    #[test]
    fn a_plan_tells_only_the_group((order, visible, target) in desks()) {
        for command in [Command::Hide, Command::NoActivate, Command::Raise, Command::Activate] {
            let Ok(got) = plan(Desk { order: &order, visible: &visible, active: Some('h'), ime_host: Some('h'), fresh: false }, target, command, owner) else { continue };
            let group = |window: char| window == target || (matches!(window, 'b' | 'c') && matches!(target, 'b' | 'c'));
            prop_assert!(got.changing.iter().chain(&got.changed).all(|told| group(told.window)));
            prop_assert!(got.paint.iter().all(|window| group(*window)));
            let shown = visible.contains(&target);
            let quiet = matches!((command, shown), (Command::Hide, false) | (Command::NoActivate, true)) || command == Command::Activate && target == 'h';
            prop_assert_eq!(got.changing.is_empty(), quiet);
            prop_assert!(command != Command::NoActivate || !got.raise);
        }
    }
}
