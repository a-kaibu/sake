use proptest::prelude::*;

use super::{Class, DEEPEST, TooDeep, resolve};

proptest! {
    #[test]
    fn only_brackets_change(picks in prop::collection::vec(0usize..7, 0..24), right in any::<bool>()) {
        let table = [(0x28, Class::On), (0x29, Class::On), (0x61, Class::L), (0x5D0, Class::R), (0x31, Class::En), (0x09, Class::S), (0x20, Class::Ws)];
        let text: Vec<(u16, Class)> = picks.iter().filter_map(|pick| table.get(*pick).copied()).collect();
        let (units, classes): (Vec<u16>, Vec<Class>) = text.into_iter().unzip();
        let mut kinds = classes.clone();
        prop_assert_eq!(resolve(&units, &classes, &mut kinds, if right { Class::R } else { Class::L }), Ok(()));
        for ((unit, before), after) in units.iter().zip(&classes).zip(&kinds) {
            let bracket = *unit == 0x28 || *unit == 0x29;
            prop_assert!(bracket || before == after);
        }
    }

    #[test]
    fn too_many_open_brackets_are_refused(extra in 1usize..8) {
        let units = vec![0x28_u16; DEEPEST.saturating_add(extra)];
        let classes = vec![Class::On; units.len()];
        let mut kinds = classes.clone();
        prop_assert_eq!(resolve(&units, &classes, &mut kinds, Class::L), Err(TooDeep));
    }
}
