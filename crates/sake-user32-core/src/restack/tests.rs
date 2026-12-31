//! 実機の記録 (guest/zorder.golden) の手と、どの並びでも成り立つ性質の試験。

use proptest::prelude::{ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, proptest};
use proptest::sample::Index;

use super::{After, Desk, Place, Plan, plan};

fn no_owner(_: char) -> Option<char> {
    None
}

fn b_owns_d(window: char) -> Option<char> {
    (window == 'd').then_some('b')
}

/// 記録の始め: 後に作ったものが前。IME のウィンドウはまだどこの上にもいない。
fn made<'a>(order: &'a [char], sunk: &'a [char], ime_host: Option<char>) -> Desk<'a, char> {
    Desk { order, sunk, ime_host, ime_owner: Some('a') }
}

fn ran(desk: Desk<'_, char>, target: char, place: Place<char>, owner: fn(char) -> Option<char>) -> Plan<char> {
    match plan(desk, target, place, owner) {
        Ok(plan) => plan,
        Err(unmeasured) => panic!("{unmeasured:?}"),
    }
}

#[test]
fn a_window_sinks_once() {
    let first = ran(made(&['c', 'b', 'a'], &[], Some('a')), 'a', Place::Bottom, no_owner);
    assert_eq!(first.changing, [('a', After::Foreign)]);
    assert_eq!(first.changed, [('a', After::Foreign)]);
    let again = ran(made(&first.order, &first.sunk, first.ime_host), 'a', Place::Bottom, no_owner);
    assert_eq!(again.changed, []);
}

#[test]
fn a_window_already_behind_is_not_moved() {
    let plan = ran(made(&['c', 'b', 'a'], &[], Some('a')), 'b', Place::Under('c'), no_owner);
    assert_eq!((plan.changing, plan.changed), (vec![('b', After::Window('c'))], vec![]));
}

#[test]
fn sinking_an_owner_takes_the_owned() {
    let plan = ran(made(&['d', 'c', 'b', 'a'], &['a'], Some('c')), 'b', Place::Bottom, b_owns_d);
    assert_eq!(plan.order, ['c', 'a', 'd', 'b']);
    assert_eq!(plan.changed, [('d', After::Window('a')), ('b', After::Window('d'))]);
}

#[test]
fn an_owned_window_comes_down_to_its_owner() {
    let plan = ran(made(&['c', 'd', 'a', 'b'], &['d', 'a', 'b'], Some('c')), 'b', Place::Top, b_owns_d);
    assert_eq!(plan.order, ['c', 'a', 'd', 'b']);
    assert_eq!(plan.changed, [('d', After::Window('a'))]);
}

/// 互いに違う名前の並び。
fn windows() -> impl Strategy<Value = Vec<u8>> {
    proptest::sample::subsequence((0u8..6).collect::<Vec<_>>(), 1..=6).prop_shuffle()
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    /// どの行き先でも、並びの中身は変わらず、沈んだものは並びの中にあり、CHANGED は CHANGING を送ったものだけが受ける。
    #[test]
    fn a_plan_only_reorders(order in windows(), target in any::<Index>(), kind in 0u8..3, above in any::<Index>()) {
        let target = order[target.index(order.len())];
        let above = order[above.index(order.len())];
        let place = match kind {
            0 => Place::Top,
            1 => Place::Bottom,
            _ => Place::Under(above),
        };
        if place == Place::Under(target) {
            return Ok(());
        }
        let desk = Desk { order: &order, sunk: &[], ime_host: None, ime_owner: None };
        let Ok(plan) = plan(desk, target, place, |_| None) else { return Ok(()) };
        let sorted = |mut of: Vec<u8>| { of.sort_unstable(); of };
        prop_assert_eq!(sorted(plan.order.clone()), sorted(order.clone()));
        prop_assert!(plan.sunk.iter().all(|window| plan.order.contains(window)));
        prop_assert!(plan.changed.iter().all(|changed| plan.changing.contains(changed)));
        match place {
            Place::Top => prop_assert_eq!(plan.order, order),
            Place::Bottom => prop_assert_eq!(plan.order.last(), Some(&target)),
            Place::Under(above) => {
                let at = plan.order.iter().position(|window| *window == above);
                prop_assert_eq!(at.map(|at| at.saturating_add(1)), plan.order.iter().position(|window| *window == target));
            }
        }
    }
}

/// 三つが一列に持つウィンドウ: c は b が、b は a が持つ (guest/dlgdeep.golden の inner・outer・owner)。
fn chain(window: char) -> Option<char> {
    match window {
        'c' => Some('b'),
        'b' => Some('a'),
        _ => None,
    }
}

#[test]
fn a_chain_of_three_moves_from_its_leaf() {
    assert_eq!(super::lineage(&['c', 'b', 'a', 'h'], 'c', &chain), Ok(vec!['c', 'b', 'a']));
    assert_eq!(super::lineage(&['c', 'b', 'a', 'h'], 'b', &chain), Err(super::Unmeasured::DeepGroup));
    assert_eq!(super::lineage(&['d', 'b', 'a'], 'b', &b_owns_d), Ok(vec!['d', 'b']));
}

proptest! {
    /// 列の形なら並びに依らず持たれる順の三つで、他のどの形の持ち主の持ち主も断る。
    #[test]
    fn a_lineage_is_the_chain_or_nothing(order in proptest::sample::subsequence(vec!['a', 'b', 'c', 'd'], 0..=4).prop_shuffle(), target in proptest::sample::select(vec!['a', 'b', 'c', 'd']), owners in proptest::collection::vec(proptest::sample::select(vec![None, Some('a'), Some('b'), Some('c')]), 4)) {
        let owner = |window: char| ['a', 'b', 'c', 'd'].iter().zip(&owners).find(|(name, _)| **name == window).and_then(|(_, holder)| *holder);
        if let Ok(found) = super::lineage(&order, target, &owner)
            && super::group(&order, target, &owner).is_err()
        {
            prop_assert_eq!(found.first(), Some(&target));
            prop_assert_eq!(found.get(1).copied(), owner(target));
            prop_assert_eq!(found.get(2).copied(), owner(target).and_then(owner));
            prop_assert!(order.iter().all(|window| found.contains(window) || owner(*window).is_none_or(|holder| !found.contains(&holder))));
        }
    }
}
