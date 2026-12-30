//! SHSearchMapInt の性質。

use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::sh_search_map_int;
use crate::testing::{place, process};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_first_equal_key_wins(pairs in proptest::collection::vec((0..4u32, 0..100u32), 0..8), key in 0..5u32) {
        let mut memory = BTreeMap::new();
        for (at, (k, v)) in (0u32..).zip(&pairs) {
            place(&mut memory, Va::new(at.saturating_mul(4).saturating_add(0x1000)), &k.to_le_bytes());
            place(&mut memory, Va::new(at.saturating_mul(4).saturating_add(0x2000)), &v.to_le_bytes());
        }
        let count = DataLength(u32::try_from(pairs.len()).unwrap());
        let found = sh_search_map_int(Guest::new(&mut memory, process()), (Va::new(0x1000), Va::new(0x2000), count, Number(key)));
        let expected = pairs.iter().find(|(k, _)| *k == key).map_or(u32::MAX, |&(_, v)| v);
        prop_assert_eq!(found, Ok(Answer::new(expected)));
    }
}
