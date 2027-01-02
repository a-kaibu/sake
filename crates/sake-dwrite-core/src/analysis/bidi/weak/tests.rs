use proptest::prelude::*;

use super::{Class, resolve};

proptest! {
    #[test]
    fn only_strong_numbers_and_neutrals_remain(picks in prop::collection::vec(0usize..12, 0..24), right in any::<bool>()) {
        let table = [Class::L, Class::R, Class::Al, Class::En, Class::Es, Class::Et, Class::An, Class::Cs, Class::Nsm, Class::Ws, Class::On, Class::S];
        let mut kinds: Vec<Class> = picks.iter().filter_map(|pick| table.get(*pick).copied()).collect();
        resolve(&mut kinds, if right { Class::R } else { Class::L });
        let only_resolved = kinds.iter().all(|kind| matches!(kind, Class::L | Class::R | Class::En | Class::An | Class::Ws | Class::On | Class::S));
        prop_assert!(only_resolved);
    }
}
