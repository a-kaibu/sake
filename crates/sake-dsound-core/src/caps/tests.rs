use proptest::prelude::*;

use super::caps_flags;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_only_the_location_bits_change(flags in any::<u32>()) {
        let want = (0..32_u32)
            .filter(|&bit| {
                let had = flags.checked_shr(bit).is_some_and(|rest| rest % 2 == 1);
                match bit {
                    2 => had && flags % 2 == 0,
                    3 => had || flags % 2 == 1 || flags.checked_shr(18).is_some_and(|rest| rest % 2 == 0),
                    _ => had,
                }
            })
            .fold(0_u32, |all, bit| all | 1_u32.rotate_left(bit));
        prop_assert_eq!(caps_flags(flags), want);
    }
}
