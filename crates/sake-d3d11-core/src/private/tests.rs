//! 付けたデータの性質。

use super::{Fetch, Kept, Private, fetch};
use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, any, prop_assert_eq, prop_oneof, proptest};
use proptest::strategy::Strategy;
use std::collections::BTreeMap;

fn kept() -> impl Strategy<Value = Kept> {
    prop_oneof![vec(any::<u8>(), 0..6).prop_map(Kept::Bytes), Just(Kept::Object(0)), any::<u32>().prop_map(Kept::Object)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 名前ごとに最後のデータが残り、手放すゲストのオブジェクトは残った物の番地だけ。
    #[test]
    fn each_name_keeps_the_last_data(sets in vec((0u8..4, proptest::option::weighted(0.8, kept())), 0..12)) {
        let (mut private, mut model) = (Private::default(), BTreeMap::new());
        for (name, new) in sets {
            let old = match &new {
                Some(new) => model.insert([name; 16], new.clone()),
                None => model.remove(&[name; 16]),
            };
            prop_assert_eq!(private.replace([name; 16], new), old);
            for name in 0..4 {
                prop_assert_eq!(private.get(&[name; 16]), model.get(&[name; 16]));
            }
        }
        let guests: Vec<u32> = model.values().filter_map(|kept| if let Kept::Object(object) = kept { (*object != 0).then_some(*object) } else { None }).collect();
        prop_assert_eq!(private.guests(), guests);
    }
}

/// オブジェクトは番地の 4 バイトとして写る。置き場は、ちょうどの大きさで足りる。
#[test]
fn the_exact_room_is_enough() {
    assert_eq!(Kept::Object(0x0102_0304).bytes(), [4, 3, 2, 1]);
    assert_eq!(Kept::Bytes(vec![7, 8]).bytes(), [7, 8]);
    assert_eq!([Some(4), Some(3), None].map(|room| fetch(Some(4), room)), [Fetch::Copy, Fetch::Short, Fetch::Size]);
    assert_eq!([Some(0), None].map(|room| fetch(None, room)), [Fetch::Missing; 2]);
}
