use proptest::prelude::*;

use super::Extension;

proptest! {
    #[test]
    fn only_the_exact_names_are_found(pick in 0..Extension::ALL.len(), at in any::<prop::sample::Index>(), byte in any::<u8>()) {
        let extension = Extension::ALL.get(pick).copied().unwrap();
        let name = extension.name().as_bytes();
        prop_assert_eq!(Extension::named(name), Some(extension));
        let mut changed = name.to_vec();
        let place = at.index(changed.len());
        let slot = changed.get_mut(place).unwrap();
        prop_assume!(*slot != byte);
        *slot = byte;
        prop_assert_eq!(Extension::named(&changed), None);
        prop_assert_eq!(Extension::named(name.get(..place).unwrap()), None);
    }
}
