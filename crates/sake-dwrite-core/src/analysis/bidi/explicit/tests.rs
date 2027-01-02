use proptest::prelude::*;

use super::{Class, DEEPEST, direction, levels};

proptest! {
    #[test]
    fn levels_stay_between_the_paragraph_and_the_limit(picks in prop::collection::vec(0usize..8, 0..200), paragraph in 0u8..2) {
        let table = [Class::Lre, Class::Rle, Class::Lro, Class::Rlo, Class::Pdf, Class::L, Class::B, Class::S];
        let classes: Vec<Class> = picks.iter().filter_map(|pick| table.get(*pick).copied()).collect();
        let units = levels(&classes, paragraph);
        prop_assert_eq!(units.len(), classes.len());
        prop_assert!(units.iter().all(|unit| unit.level >= paragraph && unit.level <= DEEPEST));
        prop_assert!(units.iter().all(|unit| (direction(unit.level) == Class::R) == (unit.level % 2 == 1)));
    }
}
