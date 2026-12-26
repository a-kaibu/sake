//! 色の値の性質。

use proptest::prelude::*;

use super::{Level, clamped};
use crate::real::Real;

proptest! {
    #[test]
    fn a_channel_is_kept_inside_or_at_an_end(bits in any::<u32>()) {
        let value = Real::from_bits(bits);
        match clamped(value) {
            Level::Inside(found) => prop_assert!(found == value && Real::ZERO.below(found) && found.below(Real::ONE)),
            Level::End(found) => prop_assert!(found == Real::ZERO || found == Real::ONE),
        }
    }
}
