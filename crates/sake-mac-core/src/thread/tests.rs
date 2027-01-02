use proptest::prelude::*;

use super::{Destructor, KEYS, Key, Keys, Specific};

proptest! {
    #[test]
    fn a_key_keeps_its_own_value(sets in prop::collection::vec((0_u64..8, any::<u64>()), 0..40)) {
        let mut keys = Keys::default();
        let mut specific = Specific::default();
        let made: Vec<Key> = std::iter::from_fn(|| keys.create(0)).take(5).collect();
        let mut model: Vec<(Key, u64)> = made.iter().map(|key| (*key, 0)).collect();
        for (key, value) in sets {
            prop_assert_eq!(specific.set(&keys, Key(key), value), made.contains(&Key(key)));
            for (_, held) in model.iter_mut().filter(|(known, _)| known.0 == key) {
                *held = value;
            }
        }
        for key in (0_u64..8).map(Key) {
            let held = model.iter().find(|(known, _)| *known == key).map(|(_, held)| *held);
            prop_assert_eq!(specific.get(&keys, key), held);
        }
    }

    #[test]
    fn destructors_end_after_so_many_rounds(values in prop::collection::vec(1_u64..100, 1..6)) {
        let mut keys = Keys::default();
        let mut specific = Specific::default();
        for value in &values {
            let key = keys.create(7).unwrap();
            specific.set(&keys, key, *value);
        }
        // (呼ばれた関数が毎回値を置き直しても、四回の巡りで尽きる)
        let mut calls = 0_usize;
        while let Some(Destructor { at, value }) = specific.next_destructor(&keys) {
            prop_assert_eq!(at, 7);
            let key = Key(u64::try_from(calls.checked_rem(values.len()).unwrap()).unwrap().wrapping_add(1));
            specific.set(&keys, key, value);
            calls = calls.wrapping_add(1);
        }
        prop_assert_eq!(calls, values.len().wrapping_mul(4));
    }
}

#[test]
fn only_so_many_keys_are_made() {
    let mut keys = Keys::default();
    assert_eq!(std::iter::from_fn(|| keys.create(0)).count(), KEYS);
}

proptest! {
    /// 番号ごとに今の値だけを持つ表と比べる。
    #[test]
    fn a_deleted_key_forgets_its_values(steps in prop::collection::vec((0_u8..3, 1_u64..6, 1_u64..100), 0..60)) {
        let mut keys = Keys::default();
        let mut specific = Specific::default();
        let mut live: sake_ordered::BTreeMap<u64, u64> = sake_ordered::BTreeMap::new();
        for (step, number, value) in steps {
            match step {
                0 => {
                    let free = (1_u64..100).find(|each| !live.contains_key(each)).unwrap();
                    prop_assert_eq!(keys.create(0), Some(Key(free)));
                    live.insert(free, 0);
                }
                1 => prop_assert_eq!(keys.delete(Key(number)), live.remove(&number).is_some()),
                _ => {
                    prop_assert_eq!(specific.set(&keys, Key(number), value), live.contains_key(&number));
                    if let Some(held) = live.get_mut(&number) {
                        *held = value;
                    }
                }
            }
            for number in 0_u64..8 {
                prop_assert_eq!(specific.get(&keys, Key(number)), live.get(&number).copied());
            }
        }
    }
}
