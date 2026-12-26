use std::ops::Bound;

use proptest::prelude::*;

use super::Table;

proptest! {
    /// 置く・外す・引く・空にするを好きな順に行っても、順の表と同じ答え。番地は覚えの欄がぶつかるものを混ぜる。
    #[test]
    fn a_table_answers_like_an_ordered_map(ops in proptest::collection::vec((0u8..5, 0u32..24, any::<u16>()), 0..200)) {
        let keys = |at: u32| if at.is_multiple_of(2) { at } else { at.wrapping_sub(1).wrapping_mul(4096) };
        let mut table: Table<u32, u16> = Table::new();
        let mut model = sake_ordered::BTreeMap::new();
        for (op, at, value) in ops {
            let key = keys(at);
            match op {
                0 => {
                    if model.get(&key).is_none() {
                        table.insert(key, value);
                        model.insert(key, value);
                    }
                }
                1 => prop_assert_eq!(table.remove(key), model.remove(&key)),
                2 => prop_assert_eq!(table.get_mut(key).map(|found| *found), model.get(&key).copied()),
                3 => {
                    let after = Bound::Excluded(key);
                    let expected = model.range((after, Bound::Unbounded)).next().or_else(|| model.iter().next()).map(|(key, _)| *key);
                    prop_assert_eq!(table.following(after), expected);
                }
                _ => {
                    let drained: Vec<u16> = table.drain().collect();
                    let expected: Vec<u16> = core::mem::take(&mut model).into_values().collect();
                    prop_assert_eq!(drained, expected);
                }
            }
            prop_assert_eq!(table.len(), model.len());
            prop_assert_eq!(table.get(key).copied(), model.get(&key).copied());
        }
        let mut seen = Vec::new();
        table.for_each(|key, value| seen.push((key, *value)));
        let expected: Vec<(u32, u16)> = model.iter().map(|(key, value)| (*key, *value)).collect();
        prop_assert_eq!(&seen, &expected);
        prop_assert_eq!(table.iter().map(|(key, value)| (*key, *value)).collect::<Vec<_>>(), expected);
    }
}
