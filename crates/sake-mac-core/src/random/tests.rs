use proptest::prelude::*;

use super::next;

proptest! {
    #[test]
    fn the_sequence_stays_in_range(state in 1_u32..0x7FFF_FFFF) {
        let following = next(state);
        prop_assert!((1..0x7FFF_FFFF).contains(&following));
    }
}

/// Park と Miller の論文の検査値: 1 から始めて 10000 番目は 1043618065。
#[test]
fn the_ten_thousandth_number_is_the_published_one() {
    assert_eq!((0..10_000).fold(1, |state, _| next(state)), 1_043_618_065);
}
