use super::{FIRST_TOKEN, Families, next_handle, next_token, utf16_bytes};
use proptest::prelude::*;

proptest! {
    #[test]
    fn handles_are_multiples_of_eight_and_grow(made in 0u32..1_000_000) {
        let (first, second) = (next_handle(made), next_handle(made.saturating_add(1)));
        prop_assert!(first.is_some_and(|handle| handle.trailing_zeros() >= 3));
        prop_assert!(first < second);
    }

    #[test]
    fn tokens_count_from_the_first(made in 0u32..1_000_000) {
        prop_assert_eq!(next_token(made), Some(FIRST_TOKEN.saturating_add(made)));
    }

    #[test]
    fn families_add_up(given in 0usize..100_000, machine in 0usize..100_000) {
        prop_assert_eq!(Families { given, machine }.total(), given.saturating_add(machine));
    }

    #[test]
    fn a_unit_is_two_bytes(units: i32) {
        let want = u32::try_from(units).map_or(0, |units| units.saturating_mul(2));
        prop_assert_eq!(utf16_bytes(units), want);
    }
}
