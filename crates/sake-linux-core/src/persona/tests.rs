use proptest::prelude::*;

use super::Persona;

proptest! {
    #[test]
    fn only_flags_without_effect_are_kept(asked in prop_oneof![any::<u32>(), Just(u32::MAX), Just(0), Just(8), Just(0x0004_0000), Just(0x0004_0008)], before in prop_oneof![Just(0_u32), Just(8), Just(0x0004_0008)]) {
        let start = Persona::default().asked(before).unwrap();
        let wanted = match asked {
            u32::MAX => Some(before),
            0 | 8 | 0x0004_0000 | 0x0004_0008 => Some(asked),
            _ => None,
        };
        prop_assert_eq!(start.asked(asked).map(Persona::value), wanted);
    }
}
