use proptest::prelude::*;

use super::recipe::items_count;
use crate::planning::Group;

proptest! {
    /// 作る面の数は、一つの面なら一、連鎖なら裏の面の数と一、ミップマップだけの組なら段の数。
    #[test]
    fn a_group_makes_every_surface(backs in 0_u32..8, levels in 1_u32..8) {
        let one = items_count(Group::One).ok();
        prop_assert_eq!(one, Some(1));
        let chain = items_count(Group::Chain(backs)).ok();
        prop_assert_eq!(chain, usize::try_from(backs.saturating_add(1)).ok());
        let mips = items_count(Group::Parts { levels, faces: 0 }).ok();
        prop_assert_eq!(mips, usize::try_from(levels).ok());
    }
}
