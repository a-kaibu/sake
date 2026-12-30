//! PathMatchSpecW の性質。

use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::path_match_spec_w;
use crate::testing::{place, process};

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn case_is_folded_before_matching(name in "[a-zA-Z]{1,6}", upper: bool) {
        let mut memory = BTreeMap::new();
        let spec = if upper { name.to_ascii_uppercase() } else { name.to_ascii_lowercase() };
        place(&mut memory, Va::new(0x1000), &wide(&name));
        place(&mut memory, Va::new(0x2000), &wide(&spec));
        let answer = path_match_spec_w(Guest::new(&mut memory, process()), (Va::new(0x1000), Va::new(0x2000)));
        prop_assert_eq!(answer, Ok(Answer::new(1)));
    }
}
