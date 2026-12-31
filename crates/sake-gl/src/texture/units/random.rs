//! 乱数の入力で性質を確かめる。

use proptest::prelude::*;
use sake_num::{Absent, OrAbsent as _};

use super::super::{Target, Textures};
use crate::shared::Shared;

proptest! {
    #[test]
    fn units_keep_and_give_back_their_names(units in proptest::collection::vec((0u32..160, 1u32..5), 0..6), later in 0u32..160) {
        let mut shared = Shared::default();
        let mut textures = Textures::START;
        let mut held = std::collections::BTreeMap::new();
        for (unit, name) in units {
            textures.switch_unit(unit);
            textures.bind(&mut shared, Target::Plane, name).map_err(|_| TestCaseError::fail("bind"))?;
            held.insert(unit, name);
        }
        textures.switch_unit(later);
        let saved = textures.all_held();
        prop_assert_eq!(saved.len(), textures.used_units());
        for unit in 0..160 {
            prop_assert_eq!(textures.bound_at(unit).held.plane.name, held.get(&unit).copied().absent_default(Absent::NotFound));
        }
        let cleared = vec![textures.bound_at(159).held; saved.len()];
        textures.place_held(&cleared);
        textures.place_held(&saved);
        prop_assert_eq!(&textures.all_held(), &saved);
        // 今の単位だけを戻すものは、他の単位に触れない。
        let own = textures.bound_at(later).held;
        textures.bind(&mut shared, Target::Plane, 9).map_err(|_| TestCaseError::fail("bind"))?;
        prop_assert!(textures.give_back(&mut shared, &own).is_ok());
        prop_assert_eq!(&textures.all_held(), &saved);
        textures.switch_unit(7);
        textures.bind(&mut shared, Target::Plane, 9).map_err(|_| TestCaseError::fail("bind"))?;
        prop_assert!(textures.give_back_all(&mut shared, &saved).is_ok());
        for unit in 0..160 {
            prop_assert_eq!(textures.bound_at(unit).held.plane.name, held.get(&unit).copied().absent_default(Absent::NotFound));
        }
    }
}
