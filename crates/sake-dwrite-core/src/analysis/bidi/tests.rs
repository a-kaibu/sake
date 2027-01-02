use proptest::prelude::*;

use super::{Unknown, levels};

proptest! {
    #[test]
    fn every_unit_gets_levels(text in prop::collection::vec(prop_oneof![Just(0x61u16), Just(0x5D0), Just(0x627), Just(0x31), Just(0x20), Just(0x28), Just(0x29), Just(0x09), Just(0x0A), Just(0x202B), Just(0x202C), 0xD800u16..0xE000, any::<u16>()], 0..32), paragraph in 0u8..2) {
        match levels(&text, paragraph) {
            Ok(found) => {
                prop_assert_eq!(found.len(), text.len());
                prop_assert!(found.iter().all(|levels| levels.resolved >= paragraph));
            }
            Err(unknown) => prop_assert_eq!(unknown, Unknown::CodesWithBrackets),
        }
    }
}
