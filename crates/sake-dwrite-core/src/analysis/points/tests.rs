use proptest::prelude::*;

use super::{breakpoints, ends_line};

#[test]
fn a_range_that_ends_a_line_needs_no_following_text() {
    assert!(ends_line(&[0x61, 0x0A]));
    assert!(!ends_line(&[0x0D]));
    assert!(!ends_line(&[0x0A, 0x61]));
    assert!(!ends_line(&[]));
}

proptest! {
    #[test]
    fn only_a_line_break_other_than_cr_ends_without_asking(mut units in prop::collection::vec(any::<u16>(), 0..8), last in prop_oneof![0u16..0x90, Just(0x2028), Just(0x2029), any::<u16>()]) {
        units.push(last);
        prop_assert_eq!(ends_line(&units), matches!(last, 0x0A..=0x0C | 0x85 | 0x2028 | 0x2029));
    }

    #[test]
    fn every_unit_has_a_breakpoint(units in prop::collection::vec(prop_oneof![0u16..0x80, any::<u16>(), 0xD800u16..0xE000], 0..24), prior in proptest::option::of(any::<u16>()), ended: bool) {
        let bytes = breakpoints(&units, prior, ended);
        prop_assert_eq!(bytes.len(), units.len());
        for pair in bytes.windows(2) {
            let (left, right) = (pair.first().copied().unwrap_or_default(), pair.get(1).copied().unwrap_or_default());
            prop_assert_eq!((left >> 2) & 3, right & 3);
        }
    }
}
