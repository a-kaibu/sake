use proptest::prelude::*;
use sake_raster::soft3d::stage::Operation;
use sake_raster::soft3d::texture::{Address, Between, Within};

use super::{Sampling, below};

/// 番号ごとの値 `set` を持つ段の状態。ほかは 0。
fn stage(set: &[(u32, u32)]) -> impl Fn(u32) -> u32 + '_ {
    move |index| set.iter().find(|(at, _)| *at == index).map_or(0, |(_, value)| *value)
}

#[test]
fn filters_choose_between_levels() {
    let between = |set: &[(u32, u32)]| Sampling::of(stage(set), &[]).between;
    assert_eq!(between(&[(16, 1), (17, 1), (18, 1)]), Between::First);
    assert_eq!(between(&[(16, 2), (17, 2), (18, 1)]), Between::First);
    assert_eq!(between(&[(16, 2), (17, 1), (18, 1)]), Between::Nearest);
    assert_eq!(between(&[(16, 1), (17, 1), (18, 2)]), Between::Nearest);
    assert_eq!(between(&[(16, 1), (17, 1), (18, 3)]), Between::Linear);
}

#[test]
fn each_state_lands_in_its_own_field() {
    let states = {
        let mut states = [0; 256];
        states[4] = 1;
        states[41] = 1;
        states[60] = 0x1234_5678;
        states[128] = 2;
        states
    };
    let read = Sampling::of(stage(&[(13, 2), (14, 4), (15, 9), (16, 1), (17, 2), (19, 1.5f32.to_bits()), (20, 3)]), &states);
    assert_eq!(read.address, [Address::Mirror, Address::Border(9)]);
    assert_eq!((read.magnified, read.reduced), (Within::Nearest, Within::Linear));
    assert_eq!((read.bias, read.least, read.stage.factor), (1.5, 3, 0x1234_5678));
    assert_eq!((read.perspective, read.keyed, read.wound), (true, true, [false, true]));
    assert_eq!(Sampling::of(stage(&[(13, 3), (14, 1)]), &[]).address, [Address::Clamp, Address::Wrap]);
    let none = Sampling::of(stage(&[]), &[]);
    assert_eq!((none.perspective, none.keyed, none.wound), (false, false, [false, false]));
}

#[test]
fn only_unmixed_levels_stop_early() {
    let first = Sampling::of(stage(&[(20, 1)]), &[]);
    assert!(!first.enough(1) && first.enough(2));
    let mixed = Sampling::of(stage(&[(18, 3)]), &[]);
    assert!(!mixed.enough(100));
}

#[test]
fn a_single_pixel_has_no_level_below() {
    assert!(!below([1, 1], [1, 1]));
    assert!(below([2, 1], [1, 1]));
    assert!(below([1, 4], [1, 2]));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_level_below_is_half_of_the_one_above(upper in [1u32..600, 1u32..600], lower in [0u32..600, 0u32..600]) {
        let half = |size: u32| if size < 2 { 1 } else { size / 2 };
        let expected = (upper[0] > 1 || upper[1] > 1) && lower == upper.map(half);
        prop_assert_eq!(below(upper, lower), expected);
        prop_assert!(below(upper, upper.map(half)) || upper == [1, 1]);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 古い装置の読み方は、巻き付きを足すだけで、`opaque` のときだけアルファの演算を頂点のままにする。
    #[test]
    fn earlier_devices_add_wrapping_and_keep_vertex_alpha(states in prop::collection::vec(0u32..3, 0..132), opaque: bool) {
        let before = Sampling::of(stage(&[]), &states);
        let mut after = before;
        after.earlier(&states, opaque);
        let set = |index: usize| states.get(index).is_some_and(|value| *value != 0);
        prop_assert_eq!(after.wound, [before.wound[0] || set(5), before.wound[1] || set(6)]);
        prop_assert_eq!(after.stage.color, before.stage.color);
        prop_assert_eq!(after.stage.alpha.operation, if opaque { Operation::Current } else { before.stage.alpha.operation });
        prop_assert_eq!(after.stage.alpha.arguments, before.stage.alpha.arguments);
    }

    /// 段を混ぜない読み方だけが、一番細かい段の後で面をたどるのをやめる。
    #[test]
    fn unmixed_levels_stop_after_the_finest(least in prop_oneof![0u32..6, any::<u32>()], mixing in 0u32..5, count in prop_oneof![0usize..8, any::<usize>()]) {
        let read = Sampling::of(stage(&[(16, 1), (17, 1), (18, mixing), (20, least)]), &[]);
        let past = u32::try_from(count).is_ok_and(|count| count > least);
        prop_assert_eq!(read.enough(count), !matches!(mixing, 2 | 3) && past);
    }
}
