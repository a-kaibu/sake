use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Bool32, DataLength};
use sake_winapi::guest::{Guest, Va};

use super::compare_string_ordinal;
use crate::compare::cstr;
use crate::testing::process;

const ONE: u32 = 0x1000;
const TWO: u32 = 0x3000;

fn put(memory: &mut BTreeMap<u32, u8>, at: u32, units: &[u16]) {
    memory.extend((at..).zip(units.iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes())));
}

proptest! {
    /// 終わりの 0 までの長さでも数えた長さでも、単位の並びの順と同じ答え。
    #[test]
    fn the_order_of_memory_matches_the_order_of_the_units(one in proptest::collection::vec(1_u16..0x80, 0..150), two in proptest::collection::vec(1_u16..0x80, 0..150), counted: bool) {
        let (_kernel, id) = process();
        let mut memory = BTreeMap::new();
        put(&mut memory, ONE, &one);
        put(&mut memory, TWO, &two);
        let length = |units: &[u16]| DataLength(if counted { u32::try_from(units.len()).unwrap_or(0) } else { u32::MAX });
        let args = (Va::new(ONE), length(&one), Va::new(TWO), length(&two), Bool32(0));
        let answer = compare_string_ordinal(Guest::new(&mut memory, id), args);
        prop_assert_eq!(answer.map(|answer| answer.value).ok(), Some(cstr(one.cmp(&two))));
    }
}
