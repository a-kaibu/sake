use proptest::prelude::*;

use super::{Asked, Persona, ThirtyTwo};

proptest! {
    #[test]
    fn only_flags_without_effect_are_kept(asked in prop_oneof![any::<u32>(), Just(u32::MAX), Just(0), Just(8), Just(0x0004_0000), Just(0x0004_0008)], before in prop_oneof![Just(0_u32), Just(8), Just(0x0004_0008)], thirty_two in prop_oneof![Just(ThirtyTwo::Available), Just(ThirtyTwo::Absent)]) {
        let Asked::Kept(start) = Persona::default().asked(before, ThirtyTwo::Available) else {
            return Err(TestCaseError::fail("始めの旗を置けない"));
        };
        let wanted = match (asked, thirty_two) {
            (u32::MAX, _) => Some(Some(before)),
            (flags, ThirtyTwo::Absent) if flags & 0xff == 8 => None,
            (0 | 8 | 0x0004_0000 | 0x0004_0008, _) => Some(Some(asked)),
            _ => Some(None),
        };
        let seen = match start.asked(asked, thirty_two) {
            Asked::Kept(kept) => Some(Some(kept.value())),
            Asked::Beyond => Some(None),
            Asked::Refused => None,
        };
        prop_assert_eq!(seen, wanted);
    }
}
