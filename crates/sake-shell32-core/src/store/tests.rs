use proptest::prelude::*;

use super::{APP_USER_MODEL, E_FAIL, Key, Kind, S_OK, Stores, Value};

fn keys() -> impl Strategy<Value = Key> {
    prop_oneof![2..=5_u32, 8..=9_u32].prop_map(|id| Key::of(APP_USER_MODEL, id).unwrap())
}

fn value_of(key: Key, seed: u16) -> Value {
    match key.kind() {
        Kind::Text => Value::Text(vec![seed | 1]),
        Kind::Flag => Value::Flag(0xFFFF),
    }
}

proptest! {
    /// 書いた鍵と消した鍵に合わせて、数・並び・値が変わる。二つ目のオブジェクトも同じものを見る。
    #[test]
    fn objects_of_one_window_show_the_same_properties(steps in prop::collection::vec((keys(), any::<bool>(), any::<u16>()), 0..16)) {
        let mut stores = Stores::default();
        stores.open(1, 7);
        stores.open(2, 7);
        let mut model: Vec<(Key, Value)> = Vec::new();
        for (key, remove, seed) in steps {
            let value = (!remove).then(|| value_of(key, seed));
            stores.set(1, true, key, value.clone()).unwrap();
            match (model.iter().position(|(held, _)| *held == key), value) {
                (Some(at), Some(value)) => model[at].1 = value,
                (Some(at), None) => { model.remove(at); }
                (None, Some(value)) => model.push((key, value)),
                (None, None) => {}
            }
            let (answered, count) = stores.count(2, true).unwrap();
            prop_assert_eq!(count as usize, model.len());
            prop_assert_eq!(answered.result, if model.is_empty() { E_FAIL } else { S_OK });
            for (index, (key, value)) in model.iter().enumerate() {
                prop_assert_eq!(stores.at(2, true, u32::try_from(index).unwrap()).unwrap().1, Some(*key));
                prop_assert_eq!(stores.get(2, true, *key).unwrap().1, Some(value.clone()));
            }
        }
    }

    /// 参照は増やした数だけ減らせて、0 で忘れる。
    #[test]
    fn references_are_counted(more in 0..8_u32) {
        let mut stores = Stores::default();
        stores.open(1, 7);
        for expected in 0..more {
            prop_assert_eq!(stores.add_reference(1), Some(expected + 2));
        }
        stores.name_unknown(1, 2).unwrap();
        prop_assert_eq!(stores.object_of(2), Some(1));
        for left in (0..=more).rev() {
            let freed = if left == 0 { vec![1, 2] } else { Vec::new() };
            prop_assert_eq!(stores.release(1), Some((left, freed)));
        }
        prop_assert_eq!(stores.object_of(1), None);
        prop_assert_eq!(stores.object_of(2), None);
    }

    /// 壊したウィンドウには書けず、値は読めず、前に読んだ並びは残る。
    #[test]
    fn a_dead_window_shows_nothing_new(key in keys(), seed in any::<u16>()) {
        let mut stores = Stores::default();
        stores.open(1, 7);
        stores.set(1, true, key, Some(value_of(key, seed))).unwrap();
        prop_assert_eq!(stores.count(1, true).unwrap().1, 1);
        prop_assert_eq!(stores.count(1, false).unwrap().1, 1);
        prop_assert_eq!(stores.get(1, false, key).unwrap().1, None);
        prop_assert_ne!(stores.set(1, false, key, Some(value_of(key, seed))).unwrap().result, S_OK);
    }
}
