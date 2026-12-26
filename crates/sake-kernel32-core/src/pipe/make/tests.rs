//! CreateNamedPipe の引数の試験: ビットを一つずつ確かめる数え方と比べる。

use super::{Asked, Refused, refused, tells_existing};
use proptest::prelude::*;

/// ビットの番号 `set` が立った値。
fn word(set: &[u32]) -> u32 {
    set.iter().fold(0, |word, bit| word | 1 << bit)
}

fn checked(open: u32, mode: u32, most: u32) -> Option<Refused> {
    let set = |word: u32, bit: u32| word >> bit & 1 == 1;
    let unknown = (0..32).any(|bit| set(open, bit) && ![0, 1, 18, 19, 24, 30, 31].contains(&bit)) || (4..32).any(|bit| set(mode, bit));
    let directionless = !set(open, 0) && !set(open, 1);
    let messages_of_bytes = set(mode, 1) && !set(mode, 2);
    if unknown || directionless || messages_of_bytes || !(1..=255).contains(&most) {
        return Some(Refused::Parameter);
    }
    set(open, 24).then_some(Refused::Privilege)
}

/// 知っているビットの和が多く、ときどき他のビットが混ざる開き方。
fn open() -> impl Strategy<Value = u32> {
    let known = prop::sample::subsequence(vec![0, 1, 18, 19, 24, 30, 31], 0..=7).prop_map(|set| word(&set));
    prop_oneof![4 => known, 1 => (0u32..32).prop_map(|bit| 3 | 1 << bit), 1 => any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn arguments_match_the_bitwise_check(open in open(), mode in prop_oneof![4 => 0u32..16, 1 => any::<u32>()], most in prop_oneof![0u32..4, 253u32..259, any::<u32>()]) {
        prop_assert_eq!(refused(Asked { open, mode, most }), checked(open, mode, most));
    }

    #[test]
    fn only_open_always_tells_of_the_pipe(how in prop_oneof![0u32..8, any::<u32>()]) {
        let expected = match how {
            4 => Some(true),
            1..=3 => Some(false),
            _ => None,
        };
        prop_assert_eq!(tells_existing(how), expected);
    }
}
