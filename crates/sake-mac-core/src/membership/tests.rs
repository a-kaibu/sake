use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{Asked, Member, answer, asks};

proptest! {
    #[test]
    fn only_the_two_queries_ask(number in prop_oneof![0x200_0000_u64..0x200_0200, any::<u64>()]) {
        let queries = [151, 310].map(|query| 0x200_0000_u64.saturating_add(query));
        prop_assert_eq!(asks(number), queries.contains(&number));
    }

    /// 番号ごとの表を引く書き方と比べる。
    #[test]
    fn a_process_is_found_by_its_number(own in (1_u32..8, 1_u32..8, 1_u32..8), others in prop::collection::vec((8_u32..16, 1_u32..8, 1_u32..8), 0..6), pid in 0_u32..18) {
        let member = |(pid, group, session): (u32, u32, u32)| Member { pid, group, session };
        let mut table = BTreeMap::new();
        for each in others.iter().rev().copied().chain([own]) {
            table.insert(each.0, (each.1, each.2));
        }
        let asked = if pid == 0 { own.0 } else { pid };
        let others: Vec<Member> = others.into_iter().map(member).collect();
        prop_assert_eq!(answer(Asked::Group, pid, member(own), &others), table.get(&asked).map(|held| held.0));
        prop_assert_eq!(answer(Asked::Session, pid, member(own), &others), table.get(&asked).map(|held| held.1));
    }
}
