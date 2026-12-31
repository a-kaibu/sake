use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};

use super::{get_computer_name_a, get_computer_name_ex_w, get_computer_name_w};
use crate::testing::process;

const BUFFER: u32 = 0x1000;
const SIZE: u32 = 0x2000;

fn memory(size: u32) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (BUFFER..).take(16).map(|at| (at, 0xEE)).collect();
    memory.extend((SIZE..).zip(size.to_le_bytes()));
    memory
}

fn word(memory: &BTreeMap<u32, u8>) -> Option<u32> {
    let bytes: Vec<u8> = (SIZE..).take(4).filter_map(|at| memory.get(&at).copied()).collect();
    bytes.try_into().ok().map(u32::from_le_bytes)
}

proptest! {
    /// 名前が収まる大きさなら名前と長さ 4、他は要る大きさ 5 で、三つの関数が同じ大きさの規則に従う。
    #[test]
    fn any_size_gets_the_name_or_the_needed_size(size in prop_oneof![0u32..12, any::<u32>()], form in 0u32..3) {
        let (_kernel, id) = process();
        let mut memory = memory(size);
        let guest = Guest::new(&mut memory, id);
        let args = (Va::new(BUFFER), Va::new(SIZE));
        let answer = match form {
            0 => get_computer_name_a(guest, args),
            1 => get_computer_name_w(guest, args),
            _ => get_computer_name_ex_w(guest, (Number(0), args.0, args.1)),
        };
        let fits = size > 4;
        prop_assert_eq!(answer.map(|answer| answer.value).ok(), Some(u32::from(fits)));
        prop_assert_eq!(word(&memory), Some(if fits { 4 } else { 5 }));
        prop_assert_eq!(memory.get(&BUFFER), Some(&if fits { b'S' } else { 0xEE }));
    }
}
