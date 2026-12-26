use proptest::prelude::*;

use super::IndexRange;
use crate::error::GlError;

fn number() -> impl Strategy<Value = u32> {
    prop_oneof![0..8_u32, Just(u32::MAX)]
}

proptest! {
    #[test]
    fn a_range_holds_the_numbers_between_its_ends(start in number(), end in number(), picks in prop::collection::vec(number(), 0..5)) {
        let range = IndexRange { start, end };
        let ordered = range.ordered().map(|range| (range.start, range.end));
        prop_assert_eq!(ordered, if end < start { Err(GlError::InvalidValue) } else { Ok((start, end)) });
        let slow = picks.iter().all(|pick| *pick >= start && *pick <= end);
        prop_assert_eq!(range.holds(&picks), slow);
    }
}
