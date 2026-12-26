//! パイプの端の権利の試験: ビットを一つずつ数える模型と比べる。

use super::{Rights, Ways};
use proptest::prelude::*;

/// 立っているビットの番号。
fn bits(value: u32) -> Vec<u32> {
    (0..32).filter(|bit| value >> bit & 1 == 1).collect()
}

/// 全ての組、一つのビット、そのいくつかの和が混ざる入力。
fn word() -> impl Strategy<Value = u32> {
    prop_oneof![any::<u32>(), prop::collection::vec(0u32..32, 0..4).prop_map(|set| set.into_iter().fold(0, |word, bit| word | 1 << bit))]
}

/// `access` で得る権利のビットの番号。測っていないビットがあれば `None`。
fn counted(access: u32) -> Option<Vec<u32>> {
    let measured = |bit: u32| bit <= 8 || (16..=20).contains(&bit) || bit == 25 || bit >= 28;
    let asked = bits(access);
    if !asked.iter().all(|bit| measured(*bit)) {
        return None;
    }
    let has = |bit| asked.contains(&bit);
    let (read, write) = (has(31) || has(28) || has(25), has(30) || has(28) || has(25));
    Some(
        (0..=8)
            .filter(|bit| match bit {
                0 => has(0) || read,
                1 => has(1) || write,
                7 => true,
                8 => has(8) || write,
                _ => has(*bit),
            })
            .collect(),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn union_and_containment_match_bit_sets(one in word(), other in word()) {
        prop_assert_eq!(bits(Rights(one).with(Rights(other)).0), bits(one | other));
        prop_assert_eq!(Rights(one).has(Rights(other)), bits(other).iter().all(|bit| bits(one).contains(bit)));
    }

    #[test]
    fn asked_rights_match_the_bitwise_count(access in prop_oneof![word(), word().prop_map(|word| word & 0xF21F_01FF)]) {
        prop_assert_eq!(Rights::asked(access).map(|rights| bits(rights.0)), counted(access));
    }

    #[test]
    fn the_server_end_follows_the_directions(inward: bool, outward: bool) {
        let expected: Vec<u32> = [(0, inward), (1, outward), (7, inward), (8, outward)].into_iter().filter(|(_, held)| *held).map(|(bit, _)| bit).collect();
        prop_assert_eq!(bits(Rights::served(Ways { inward, outward }).0), expected);
    }
}
