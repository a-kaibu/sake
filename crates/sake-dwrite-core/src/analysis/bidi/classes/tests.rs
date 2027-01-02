use proptest::prelude::*;

use super::{BRACKETS, CLASSES, Class, bracket_of, class_of};

proptest! {
    #[test]
    fn a_point_has_the_class_of_the_range_holding_it(point in prop_oneof![0u32..0x3100, 0xFE00u32..0xFF00, 0u32..0x11_0000]) {
        let holding = CLASSES.iter().find(|(first, last, _)| (*first..=*last).contains(&point)).map_or(Class::L, |(_, _, class)| *class);
        let class = class_of(point);
        let variation = matches!(point, 0x180B..=0x180D | 0x180F | 0xFE00..=0xFE0F | 0xE_0100..=0xE_01EF);
        prop_assert_eq!(class, if variation { Class::Bn } else { holding });
    }

    #[test]
    fn codes_are_removed(point in prop_oneof![0x2000u32..0x2080, 0u32..0x11_0000]) {
        let class = class_of(point);
        prop_assert_eq!(class.is_code(), matches!(point, 0x202A..=0x202E));
        prop_assert_eq!(class.is_removed(), class.is_code() || class == Class::Bn);
    }

    #[test]
    fn brackets_come_in_pairs(at in 0..BRACKETS.len()) {
        let (own, other, opens) = BRACKETS.get(at).copied().ok_or_else(|| TestCaseError::fail("表の外"))?;
        prop_assert_eq!(bracket_of(own), Some((other, opens)));
        prop_assert_eq!(bracket_of(other), Some((own, !opens)));
    }
}
