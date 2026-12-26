//! 表の引き方の試験。

use super::{GROUP_BITS, group_at, within};
use proptest::prelude::*;

proptest! {
    #[test]
    fn a_point_takes_the_group_of_the_last_range_before_it(firsts in proptest::collection::btree_set(0_u32..0x300, 0..8), point in 0_u32..0x320) {
        let runs: Vec<[u8; 4]> = firsts.iter().zip(0_u32..).map(|(first, group)| (first.strict_shl(GROUP_BITS) | group).to_le_bytes()).collect();
        let expected = firsts.iter().take_while(|first| **first <= point).count().checked_sub(1);
        prop_assert_eq!(group_at(&runs, point), expected);
    }

    #[test]
    fn an_odd_number_of_edges_below_is_inside(edges in proptest::collection::btree_set(0_u32..0x300, 0..8), point in 0_u32..0x320) {
        let held: Vec<[u8; 4]> = edges.iter().map(|edge| edge.to_le_bytes()).collect();
        prop_assert_eq!(within(&held, point), edges.iter().filter(|edge| **edge <= point).count() & 1 == 1);
    }
}
