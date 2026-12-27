use proptest::prelude::*;

use super::moment;

proptest! {
    #[test]
    fn a_moment_is_the_ticks_cut_to_microseconds(ticks: u64) {
        let got = moment(ticks);
        prop_assert!(got.microseconds < 1_000_000);
        let microseconds = u128::from(got.seconds).wrapping_mul(1_000_000).wrapping_add(u128::from(got.microseconds));
        prop_assert_eq!(microseconds, u128::from(ticks / 10));
    }
}
