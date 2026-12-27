use proptest::prelude::*;

use super::*;
use crate::fonts::{JAPANESE, WESTERN, family_named};

/// 全ての家族。
fn families() -> Vec<&'static FamilyRow> {
    [WESTERN.shapes, WESTERN.typographic, JAPANESE.shapes, JAPANESE.typographic].into_iter().flatten().collect()
}

fn shape() -> impl Strategy<Value = Shape> {
    (1_i32..1000, 1_i32..10, 0_i32..3).prop_map(|(weight, stretch, style)| Shape { weight, stretch, style })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_match_is_one_of_the_given_fonts(at in any::<prop::sample::Index>(), wanted in shape(), keep: u64) {
        let all = families();
        let family = *at.get(&all);
        let some: Vec<_> = family.real.iter().enumerate().filter(|(at, _)| keep.checked_shr(u32::try_from(*at % 64).unwrap()).is_some_and(|bits| bits & 1 != 0)).map(|(_, row)| *row).collect();
        let chosen = first_of(family, &some, wanted);
        prop_assert_eq!(chosen.is_some(), !some.is_empty());
        prop_assert!(chosen.is_none_or(|look| some.contains(&look.row)));
        let held: Vec<_> = some.iter().map(|row| (*row, Some(true))).collect();
        prop_assert!(first_held(family, &held, wanted).is_ok_and(|held| held == chosen));
        let refused: Vec<_> = some.iter().map(|row| (*row, Some(false))).collect();
        prop_assert!(first_held(family, &refused, wanted).is_ok_and(|held| held.is_none()));
    }

    #[test]
    fn a_family_is_found_by_any_of_its_names(at in any::<prop::sample::Index>(), shout: bool) {
        let rows = WESTERN.shapes;
        let family = &rows[at.index(rows.len())];
        for (_, name) in family.names {
            let written = if shout { name.to_ascii_uppercase() } else { name.to_ascii_lowercase() };
            let units: Vec<u16> = written.encode_utf16().collect();
            let found = family_named(rows, &units).map(|at| &rows[at]);
            prop_assert!(found.is_some_and(|found| found.names.iter().any(|(_, other)| crate::fonts::alike(other, &units))));
        }
        prop_assert_eq!(family_named(rows, &[0]), None);
    }
}
