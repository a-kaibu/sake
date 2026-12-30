use proptest::prelude::*;

use crate::objects::Alias;
use super::{APP_USER_MODEL, E_FAIL, Key, Kind, Opened, S_OK, Stores, Target, Value};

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
        stores.open(Opened { object: 1, window: 7 });
        stores.open(Opened { object: 2, window: 7 });
        let mut model: Vec<(Key, Value)> = Vec::new();
        for (key, remove, seed) in steps {
            let value = (!remove).then(|| value_of(key, seed));
            stores.set(Target { object: 1, alive: true }, key, value.clone()).unwrap();
            match (model.iter().position(|(held, _)| *held == key), value) {
                (Some(at), Some(value)) => model[at].1 = value,
                (Some(at), None) => { model.remove(at); }
                (None, Some(value)) => model.push((key, value)),
                (None, None) => {}
            }
            let (answered, count) = stores.count(Target { object: 2, alive: true }).unwrap();
            prop_assert_eq!(usize::try_from(count).unwrap(), model.len());
            prop_assert_eq!(answered.result, if model.is_empty() { E_FAIL } else { S_OK });
            for (index, (key, value)) in model.iter().enumerate() {
                prop_assert_eq!(stores.at(Target { object: 2, alive: true }, u32::try_from(index).unwrap()).unwrap().1, Some(*key));
                prop_assert_eq!(stores.get(Target { object: 2, alive: true }, *key).unwrap().1, Some(value.clone()));
            }
        }
    }

    /// 参照は増やした数だけ減らせて、0 で忘れる。
    #[test]
    fn references_are_counted(more in 0..8_u32) {
        let mut stores = Stores::default();
        stores.open(Opened { object: 1, window: 7 });
        for expected in 0..more {
            prop_assert_eq!(stores.objects.add_reference(1), Some(expected.wrapping_add(2)));
        }
        stores.objects.name_unknown(Alias { object: 1, pointer: 2 }).unwrap();
        prop_assert_eq!(stores.objects.unknown_of(1), Some(2));
        prop_assert_eq!(stores.window_of(1), Some(7));
        prop_assert_eq!(stores.objects.object_of(2), Some(1));
        for left in (0..=more).rev() {
            let freed = if left == 0 { vec![1, 2] } else { Vec::new() };
            prop_assert_eq!(stores.objects.release(1), Some((left, freed)));
        }
        prop_assert_eq!(stores.objects.object_of(1), None);
        prop_assert_eq!(stores.objects.object_of(2), None);
    }

    /// 壊したウィンドウには書けず、値は読めず、前に読んだ並びは残る。
    #[test]
    fn a_dead_window_shows_nothing_new(key in keys(), seed in any::<u16>()) {
        let mut stores = Stores::default();
        stores.open(Opened { object: 1, window: 7 });
        stores.set(Target { object: 1, alive: true }, key, Some(value_of(key, seed))).unwrap();
        prop_assert_eq!(stores.count(Target { object: 1, alive: true }).unwrap().1, 1);
        prop_assert_eq!(stores.count(Target { object: 1, alive: false }).unwrap().1, 1);
        prop_assert_eq!(stores.get(Target { object: 1, alive: false }, key).unwrap().1, None);
        prop_assert_ne!(stores.set(Target { object: 1, alive: false }, key, Some(value_of(key, seed))).unwrap().result, S_OK);
    }

    /// 空の文字列は断り、在る値を消す。
    #[test]
    fn an_empty_text_removes_the_value(seed in any::<u16>()) {
        let mut stores = Stores::default();
        stores.open(Opened { object: 1, window: 7 });
        let target = Target { object: 1, alive: true };
        let key = Key::of(APP_USER_MODEL, 5).unwrap();
        stores.set(target, key, Some(value_of(key, seed))).unwrap();
        prop_assert_ne!(stores.set(target, key, Some(Value::Text(Vec::new()))).unwrap().result, S_OK);
        prop_assert_eq!(stores.get(target, key).unwrap().1, None);
    }
}
