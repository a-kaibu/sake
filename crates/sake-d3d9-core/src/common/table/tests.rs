use proptest::prelude::*;

use super::*;
use crate::common::lives::{release, retain};

/// 部分か、私有のデータで別のオブジェクトを持てる種類。
struct Plain(Option<u32>);

impl Counting<Holding> for Plain {
    fn part_of(&self) -> Option<u32> {
        self.0
    }

    fn remains(self, _: u32, _: &mut Table<Self, Holding>) -> Result<Remains<Va>, Refused> {
        Ok(Remains { pinned: Vec::new(), parts: Vec::new(), memory: None, referenced: Vec::new() })
    }
}

struct Holding(u32);

impl Held for Holding {
    fn referenced(&self) -> Option<u32> {
        Some(self.0)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_new_object_holds_only_what_was_given(refs in any::<u32>(), owner in any::<Option<u32>>()) {
        let object: Object<u8> = Object::new(refs, owner, 7);
        prop_assert_eq!((object.refs, object.pins, object.owner, object.priority, object.kind), (refs, 0, owner, 0, 7));
        prop_assert!(object.private.is_empty());
        prop_assert_eq!(object.is_held(), refs > 0);
    }

    #[test]
    fn taking_an_object_lets_go_of_what_it_holds(extra in 1u32..5) {
        let mut table: Table<Plain, Holding> = BTreeMap::new();
        table.insert(1, Object::new(extra, None, Plain(None)));
        let mut holder = Object::new(1, None, Plain(None));
        holder.private.insert([0; 4], Holding(1));
        table.insert(2, holder);
        let (left, _) = release(&mut table, 2).expect("表にある");
        prop_assert_eq!(left, 0);
        prop_assert_eq!(table.get(&1).map(|object| object.refs), extra.checked_sub(1).filter(|refs| *refs > 0));
    }

    #[test]
    fn a_part_counts_for_its_whole(refs in 1u32..5) {
        let mut table: Table<Plain, Holding> = BTreeMap::new();
        table.insert(1, Object::new(refs, None, Plain(None)));
        table.insert(2, Object::new(0, None, Plain(Some(1))));
        prop_assert_eq!(retain(&mut table, 2), Ok(refs.saturating_add(1)));
        prop_assert_eq!(table.get(&2).map(|object| object.refs), Some(0));
    }
}
