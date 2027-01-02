use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn members_follow_their_parents(made in 1_u32..6, parent in 2_u32..50) {
        let child = parent.saturating_add(100);
        let mut spaces = Cgroups::default();
        prop_assert_eq!(spaces.number(parent), None);
        for nth in 0..made {
            spaces.create(parent, Place::INITIAL);
            prop_assert_eq!(spaces.number(parent), Some(0xF000_C000_u32.saturating_add(nth)));
        }
        let number = spaces.number(parent);
        prop_assert_eq!(number.and_then(|number| spaces.owner_numbered(number)), Some(Place::INITIAL));
        prop_assert_eq!(spaces.owner_numbered(0xF000_C000_u32.saturating_add(made)), None);
        spaces.fork(Fork { parent, child });
        prop_assert_eq!(spaces.number(child), number);
        spaces.renumber(Renumbering { from: child, to: 1 });
        prop_assert_eq!(spaces.number(1), number);
        spaces.join(1, None);
        prop_assert_eq!(spaces.number(1), None);
        spaces.join(1, number);
        prop_assert_eq!(spaces.number(1), number);
        spaces.forget(1);
        prop_assert_eq!(spaces.number(1), None);
    }
}
