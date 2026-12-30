use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn references_count_like_a_number(steps in proptest::collection::vec(any::<bool>(), 0..40)) {
        let mut objects = Objects::default();
        objects.open(16, 'x');
        let named = objects.name_unknown(Alias { object: 16, pointer: 32 });
        prop_assert!(named.is_some());
        let mut count = 1u32;
        for add in steps {
            prop_assert_eq!(objects.object_of(32), Some(16));
            prop_assert_eq!(objects.object_of(16), Some(16));
            prop_assert_eq!(objects.unknown_of(16), Some(32));
            prop_assert_eq!(objects.get(16), Some(&'x'));
            prop_assert_eq!(objects.get_mut(16).map(|value| *value), Some('x'));
            if add {
                count = count.saturating_add(1);
                prop_assert_eq!(objects.add_reference(16), Some(count));
            } else {
                count = count.saturating_sub(1);
                let released = objects.release(16);
                prop_assert_eq!(released.as_ref().map(|(left, _)| *left), Some(count));
                if count == 0 {
                    prop_assert_eq!(released.map(|(_, freed)| freed), Some(vec![16, 32]));
                    prop_assert_eq!(objects.object_of(32), None);
                    prop_assert_eq!(objects.add_reference(16), None);
                    break;
                }
            }
        }
    }
}
