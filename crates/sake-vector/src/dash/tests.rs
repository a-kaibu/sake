//! 点線の位置の性質。

use proptest::prelude::*;

use super::phase;
use crate::real::Real;
use crate::real::Double;

/// 整数 `value` の倍精度の数。
fn whole(value: i32) -> Double {
    Double::of(Real::from_int(value))
}

proptest! {
    #[test]
    fn a_phase_lies_in_the_period(period in 1..200_i32, offset in -2000..2000_i32) {
        let found = phase(whole(period), whole(offset));
        prop_assert!(found.is_ok_and(|at| whole(0).at_most(at) && at.below(whole(period))));
    }

    #[test]
    fn a_period_that_does_not_advance_is_refused(period in -200..=0_i32, offset in -2000..2000_i32) {
        prop_assert!(phase(whole(period), whole(offset)).is_err());
    }
}
