use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::{get_computer_name_a, get_computer_name_ex_a, get_computer_name_ex_w, get_computer_name_w};
use crate::testing::process;
use crate::word::FALSE;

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

proptest! {
    /// A の拡張の形は、ドメインの形が空で、他は名前。8 以上の形は断る。
    #[test]
    fn the_extended_forms_answer_by_format(format in 0_u32..10, size in 0_u32..8) {
        let mut memory = memory(size);
        let answer = get_computer_name_ex_a(Guest::sole(&mut memory), (Number(format), Va::new(BUFFER), Va::new(SIZE)));
        let Ok(answer) = answer else { return Err(TestCaseError::fail("止まった")) };
        if format >= 8 {
            prop_assert_eq!(answer, Answer::fail(WinError::INVALID_PARAMETER, FALSE));
        } else {
            let length = if format == 2 || format == 6 { 0 } else { 4 };
            prop_assert_eq!(answer.value, u32::from(size > length));
            prop_assert_eq!(word(&memory), Some(if size > length { length } else { length.saturating_add(1) }));
        }
    }
}
