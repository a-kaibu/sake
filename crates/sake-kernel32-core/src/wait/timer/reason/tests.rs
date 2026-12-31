//! 理由の確かめの性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};

use super::refusal;
use crate::testing::process;

const AT: u32 = 0x1000;
const TEXT: u32 = 0x2000;

fn put(memory: &mut BTreeMap<u32, u8>, at: u32, words: &[u32]) {
    for (to, byte) in (at..).zip(words.iter().flat_map(|word| word.to_le_bytes())) {
        memory.insert(to, byte);
    }
}

proptest! {
    #[test]
    fn a_reason_is_refused_by_its_shape(version in 0_u32..2, kind in prop_oneof![Just(1_u32), Just(2), Just(0x8000_0000), Just(3)], first in prop_oneof![Just(0_u32), Just(TEXT), Just(TEXT + 1)], empty in any::<bool>()) {
        let (_, id) = process();
        let mut memory = BTreeMap::default();
        put(&mut memory, AT, &[version, kind, first, 0, 0, 0]);
        put(&mut memory, TEXT, &[if empty { 0 } else { 0x0041 }, 0]);
        let got = refusal(&mut Guest::new(&mut memory, id), Va::new(AT)).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        let expected = match (version, kind) {
            (0, 1) if first == 0 => Some(WinError::INVALID_PARAMETER),
            (0, 1) if first % 2 == 1 => Some(WinError::MISALIGNED_REASON),
            (0, 1) => empty.then_some(WinError::INVALID_PARAMETER),
            (0, 2 | 0x8000_0000) => None,
            _ => Some(WinError::INVALID_PARAMETER),
        };
        prop_assert_eq!(got, expected);
    }
}
