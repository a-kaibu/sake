//! [`super::painted`] の性質。

use super::{Painted, painted};
use proptest::prelude::*;

proptest! {
    #[test]
    fn frames_follow_the_type_bits(style in any::<u32>()) {
        let kind = style & 0x1F;
        let found = painted(style);
        prop_assert_eq!(found, painted(kind));
        prop_assert_eq!(found.is_some(), (4..=9).contains(&kind));
        prop_assert_eq!(matches!(found, Some(Painted::Frame(_))), (7..=9).contains(&kind));
    }
}
