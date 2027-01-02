use proptest::prelude::*;

use super::Extension;

proptest! {
    #[test]
    fn only_the_exact_names_are_found(pick in 0..Extension::ALL.len(), at in any::<prop::sample::Index>(), byte in any::<u8>()) {
        let extension = Extension::ALL.get(pick).copied().unwrap();
        let name = extension.name().as_bytes();
        prop_assert_eq!(Extension::named(name), Some(extension));
        prop_assert_eq!(extension.in_driver(), name == b"glColorSubTableEXT");
        let mut changed = name.to_vec();
        let place = at.index(changed.len());
        let slot = changed.get_mut(place).unwrap();
        prop_assume!(*slot != byte);
        *slot = byte;
        // 一字違いでも別の名前になるのは、番号の型の違う二つ (fv と iv) だけ。
        let pair = [Extension::GetColorTableParameterFloat, Extension::GetColorTableParameterInt];
        let other = pair.into_iter().find(|other| other.name().as_bytes() == changed.as_slice());
        prop_assert_eq!(Extension::named(&changed), other);
        prop_assert_eq!(Extension::named(name.get(..place).unwrap()), None);
    }
}
