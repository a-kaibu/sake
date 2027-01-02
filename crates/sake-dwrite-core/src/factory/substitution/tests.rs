use proptest::prelude::*;
use sake_winapi::guest::Va;

use super::*;
use crate::factory::makers::tests::{Held, NAME, asked, makers, memory, out};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_name_decides_the_substitution(method in 0_u32..7, found in prop_oneof![Just(Found::Exact), Just(Found::Shortened), Just(Found::Unknown)]) {
        let (mut table, mut memory) = (Held(found), memory());
        makers(&mut table, &mut memory).guest.write(Va::new(NAME), b"j\0a\0\0\0").unwrap();
        let args = (ComObject(1), EnumNumber(method), Va::new(NAME), Bool32(0), out());
        let asked_for = asked(CreateNumberSubstitution::start(makers(&mut table, &mut memory), args));
        let expected = match (method_of(method), found) {
            (None, _) => Wanted::Thrown(None),
            (Some(Method::Keep), _) | (Some(_), Found::Exact | Found::Shortened) => Wanted::Substitution(crate::analysis::numbers::rules::Digits::Keep),
            (Some(_), Found::Unknown) => Wanted::Thrown(Some(WinError::INVALID_PARAMETER)),
        };
        prop_assert_eq!(asked_for, Ok(expected));
    }
}
