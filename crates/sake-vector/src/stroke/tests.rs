//! 線の書式の性質。

use proptest::prelude::*;

use super::{acceptable, pattern};

proptest! {
    #[test]
    fn only_a_listed_dash_style_has_a_pattern(style in any::<u32>()) {
        prop_assert_eq!(pattern(style).is_some(), style < 5);
    }

    #[test]
    fn an_unknown_cap_is_never_acceptable(cap in 4..u32::MAX, given in any::<bool>(), count in any::<u32>()) {
        prop_assert!(!acceptable([cap, 0, 0, 0, 0, 0, 0], given, count));
    }
}
