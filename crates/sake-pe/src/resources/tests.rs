//! 資源の表への問いの性質。種類・名前・データを並べただけの列を端から見た答えと比べる。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{Data, Key, Resources};

/// 小さな範囲の鍵 (種類と名前が重なりやすい)。
fn key() -> impl Strategy<Value = Key> {
    prop_oneof![(1u16..4).prop_map(Key::Id), prop::collection::vec(0x41u16..0x43, 0..3).prop_map(Key::Name)]
}

/// ディレクトリの項目の順での、鍵の並び。文字列が先で、それぞれは小さい順。
fn place(key: &Key) -> (bool, Vec<u16>) {
    match key {
        Key::Name(units) => (false, units.clone()),
        Key::Id(number) => (true, vec![*number]),
    }
}

/// 重なりを除いて、ディレクトリの順に並べた鍵。
fn listed<'a>(keys: impl Iterator<Item = &'a Key>) -> Vec<&'a Key> {
    let mut found: Vec<&Key> = Vec::new();
    for key in keys {
        if !found.contains(&key) {
            found.push(key);
        }
    }
    found.sort_by_key(|key| place(key));
    found
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 種類と名前の一覧、種類の有無、一つだけの資源は、列を端から見た答えと同じ。
    #[test]
    fn questions_match_a_walk_over_the_rows(rows in prop::collection::vec(((key(), key()), prop::collection::vec(any::<(u16, u32, u32, u32)>(), 0..3)), 0..6), asked in key(), number in 1u16..4) {
        let entries: BTreeMap<(Key, Key), Vec<Data>> =
            rows.into_iter().map(|(keys, data)| (keys, data.into_iter().map(|(language, rva, size, entry)| Data { language, rva, size, entry }).collect())).collect();
        let resources = Resources::of(entries.clone());
        prop_assert_eq!(resources.kinds(), listed(entries.keys().map(|(kind, _)| kind)));
        prop_assert_eq!(resources.names(&asked), listed(entries.keys().filter(|(kind, _)| *kind == asked).map(|(_, name)| name)));
        prop_assert_eq!(resources.has_kind(&asked), entries.keys().any(|(kind, _)| *kind == asked));
        let of_kind: Vec<Data> = entries.iter().filter(|((kind, _), _)| *kind == Key::Id(number)).flat_map(|(_, data)| data.iter().copied()).collect();
        prop_assert_eq!(resources.only(number), if let [only] = of_kind[..] { Some(only) } else { None });
    }
}
