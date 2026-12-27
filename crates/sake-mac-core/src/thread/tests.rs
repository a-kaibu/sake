use proptest::prelude::*;

use super::{KEYS, Key, Keys};

proptest! {
    #[test]
    fn a_key_keeps_its_own_value(sets in prop::collection::vec((0_u64..8, any::<u64>()), 0..40)) {
        let mut keys = Keys::default();
        let made: Vec<Key> = std::iter::from_fn(|| keys.create()).take(5).collect();
        let mut model: Vec<(Key, u64)> = made.iter().map(|key| (*key, 0)).collect();
        for (key, value) in sets {
            prop_assert_eq!(keys.set(Key(key), value), made.contains(&Key(key)));
            for (_, held) in model.iter_mut().filter(|(known, _)| known.0 == key) {
                *held = value;
            }
        }
        for key in (0_u64..8).map(Key) {
            let held = model.iter().find(|(known, _)| *known == key).map(|(_, held)| *held);
            prop_assert_eq!(keys.get(key), held);
        }
    }
}

#[test]
fn only_so_many_keys_are_made() {
    let mut keys = Keys::default();
    assert_eq!(std::iter::from_fn(|| keys.create()).count(), KEYS);
}
