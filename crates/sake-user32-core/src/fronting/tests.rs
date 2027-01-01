//! 実機の記録 (guest/activate.golden) の手と、どの並びでも成り立つ性質の試験。

use proptest::prelude::{Just, ProptestConfig, Strategy, prop_assert, prop_assert_eq, proptest};

use super::{Desk, Plan, To, heir, owned_by, plan, trailing};
use crate::showing::{Behind, Told};

/// 記録のウィンドウ: c は b が持つ。
fn owner(window: char) -> Option<char> {
    (window == 'c').then_some('b')
}

fn ran(order: &[char], host: char, target: char, to: To<char>) -> Plan<char> {
    match plan(Desk { order, ime_host: Some(host) }, target, to, owner) {
        Ok(plan) => plan,
        Err(unmeasured) => panic!("{unmeasured:?}"),
    }
}

fn told(window: char, behind: Behind<char>, flags: u32) -> Told<char> {
    Told { window, behind, flags }
}

#[test]
fn activating_moves_the_group_and_tells_it() {
    let got = ran(&['a', 'c', 'b', 'h'], 'a', 'b', To::Active);
    assert_eq!(got.changing, [told('c', Behind::Foreign, 0x13), told('b', Behind::Window('c'), 0x3)]);
    assert_eq!(got.changed, [told('c', Behind::Foreign, 0x1813), told('b', Behind::Window('c'), 0x1803)]);
}

#[test]
fn an_ime_window_inside_the_group_repaints_the_activated_window() {
    let got = ran(&['c', 'b', 'a', 'h'], 'b', 'c', To::Active);
    assert_eq!(got.changing, [told('c', Behind::Foreign, 0x3), told('b', Behind::Foreign, 0x13)]);
    assert_eq!((got.moved, got.changed), (false, vec![told('c', Behind::Foreign, 0x1803)]));
}

#[test]
fn an_ime_window_above_the_group_repaints_nothing() {
    let got = ran(&['c', 'b', 'a', 'h'], 'c', 'b', To::Active);
    assert_eq!((got.moved, got.changed), (false, Vec::new()));
}

#[test]
fn sinking_tells_the_bottom() {
    let got = ran(&['a', 'c', 'b', 'h'], 'h', 'a', To::Bottom);
    assert_eq!(got.changed, [told('a', Behind::Bottom, 0x1813)]);
    let group = ran(&['c', 'b', 'a', 'h'], 'h', 'b', To::Bottom);
    assert_eq!(group.changing, [told('c', Behind::Window('h'), 0x13), told('b', Behind::Window('c'), 0x13)]);
}

fn desks() -> impl Strategy<Value = (Vec<char>, char, char)> {
    Just(vec!['a', 'b', 'c', 'd', 'h']).prop_shuffle().prop_flat_map(|order| (Just(order.clone()), proptest::sample::select(order.clone()), proptest::sample::select(order)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// どの並びでも、知らせるのは持ち主の組だけで、順が変わらなければ他のウィンドウは知らされない。
    #[test]
    fn a_plan_tells_only_the_group((order, host, target) in desks()) {
        for to in [To::Top, To::Bottom, To::Active, To::Under('a')] {
            let Ok(got) = plan(Desk { order: &order, ime_host: Some(host) }, target, to, owner) else { continue };
            prop_assert!(got.changing.iter().chain(&got.changed).all(|told| got.group.contains(&told.window)));
            prop_assert_eq!(got.changing.len(), got.group.len());
            prop_assert!(got.moved || got.changed.len() <= 1);
        }
    }
}

proptest! {
    #[test]
    fn the_trailing_windows_chain_from_the_head(order in proptest::collection::vec(0_u8..16, 0..12), owned in 0_u16..=u16::MAX) {
        let member = |window: u8| owned.checked_shr(u32::from(window)).is_some_and(|bits| bits & 1 != 0);
        let chain = trailing(&order, 99, member);
        let members: Vec<u8> = order.iter().copied().filter(|window| member(*window)).collect();
        prop_assert_eq!(chain.iter().map(|(window, _)| *window).collect::<Vec<_>>(), members.clone());
        prop_assert_eq!(chain.iter().map(|(_, above)| *above).collect::<Vec<_>>(), std::iter::once(99).chain(members.iter().copied()).take(members.len()).collect::<Vec<_>>());
    }
}

proptest! {
    #[test]
    fn the_heir_is_the_frontmost_window_not_owned_by_the_gone((order, shown, gone) in (proptest::collection::vec(0_u8..8, 0..8), 0_u8..=u8::MAX, 0_u8..8)) {
        // 番号の大きいウィンドウは、一つ小さい番号のウィンドウに持たれる (4 を除く)。
        let owner = |window: u8| window.checked_sub(1).filter(|_| window != 4);
        let seen = |window: u8| shown.checked_shr(u32::from(window)).is_some_and(|bits| bits & 1 != 0);
        let under = |window: u8| window >= gone && (window < 4) == (gone < 4);
        let want = order.iter().copied().find(|window| seen(*window) && !under(*window));
        // 持ち主の鎖は並びより長く辿らないので、鎖の全部が入る並びで比べる。
        let mut whole = order.clone();
        whole.extend(0..8);
        let want = want.or_else(|| (0..8).find(|window| seen(*window) && !under(*window)));
        prop_assert_eq!(heir(&whole, gone, seen, owner), want);
    }
}

proptest! {
    #[test]
    fn the_owned_windows_keep_their_order(order in Just((0_u8..8).collect::<Vec<_>>()).prop_shuffle(), root in 0_u8..8) {
        // 番号の大きいウィンドウは、一つ小さい番号のウィンドウに持たれる (4 を除く)。
        let owner = |window: u8| window.checked_sub(1).filter(|_| window != 4);
        let want: Vec<u8> = order.iter().copied().filter(|window| *window > root && (*window < 4) == (root < 4)).collect();
        prop_assert_eq!(owned_by(&order, root, owner), want);
    }
}
