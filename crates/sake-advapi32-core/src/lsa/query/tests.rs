use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn the_classes_split_as_measured(class in 0_u32..40) {
        let expected = match class {
            0 | 9..=11 => Some(Class::Invalid),
            13 => Some(Class::Untouched),
            1 | 2 | 4 => Some(Class::Guarded),
            _ if class <= 16 => Some(Class::Public),
            _ => None,
        };
        prop_assert_eq!(class_of(class), expected);
    }
}
