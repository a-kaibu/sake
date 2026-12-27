use proptest::prelude::*;

use super::Extend;

/// 並びを一つずつ伸ばして書いた、`at` の位置の番号。
fn unrolled(mode: Extend, at: i32, size: u32) -> u32 {
    let forward: Vec<u32> = (0..size).collect();
    let period: Vec<u32> = match mode {
        Extend::Clamp => return u32::try_from(at).map_or(0, |at| at.min(size.saturating_sub(1))),
        Extend::Wrap => forward,
        Extend::Mirror => forward.iter().copied().chain(forward.iter().rev().copied()).collect(),
    };
    let length = i32::try_from(period.len()).unwrap();
    period[usize::try_from(at.rem_euclid(length)).unwrap()]
}

proptest! {
    #[test]
    fn indexes_follow_an_unrolled_row(at in prop_oneof![-40i32..40, any::<i32>()], size in 1u32..9) {
        for mode in [Extend::Clamp, Extend::Wrap, Extend::Mirror] {
            prop_assert_eq!(mode.index(at, size), unrolled(mode, at, size));
        }
    }

    #[test]
    fn numbers_name_the_modes(number in 0u32..6) {
        let known = [Extend::Clamp, Extend::Wrap, Extend::Mirror];
        prop_assert_eq!(Extend::of(number), usize::try_from(number).ok().and_then(|number| known.get(number).copied()));
    }
}
