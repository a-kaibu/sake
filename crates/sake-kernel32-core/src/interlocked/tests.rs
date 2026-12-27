use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Number;
use sake_winapi::guest::{Access, Guest, Va};
use sake_winapi::step::Halt;

use super::{
    initialize_slist_head, interlocked_compare_exchange, interlocked_decrement, interlocked_exchange, interlocked_exchange_add,
    interlocked_increment,
};
use crate::testing::process;

/// 値の番地。
const AT: u32 = 0x1001;

fn word(memory: &BTreeMap<u32, u8>) -> u32 {
    u32::from_le_bytes([0u32, 1, 2, 3].map(|offset| *memory.get(&AT.saturating_add(offset)).unwrap()))
}

proptest! {
    #[test]
    fn each_exchange_answers_its_value(old in any::<u32>(), value in any::<u32>(), same in any::<bool>(), short in 0u32..4) {
        let (_kernel, id) = process();
        let comparand = if same { old } else { old.wrapping_add(1) };
        let mut memory: BTreeMap<u32, u8> = (AT..).zip(old.to_le_bytes()).collect();
        let (target, number) = (Va::new(AT), Number(value));
        for (call, answer, after) in [
            (0, old.wrapping_add(1), old.wrapping_add(1)),
            (1, old.wrapping_sub(1), old.wrapping_sub(1)),
            (2, old, value),
            (3, old, old.wrapping_add(value)),
            (4, old, if same { value } else { old }),
        ] {
            let mut memory = memory.clone();
            let guest = Guest::new(&mut memory, id);
            let got = match call {
                0 => interlocked_increment(guest, (target,)),
                1 => interlocked_decrement(guest, (target,)),
                2 => interlocked_exchange(guest, (target, number)),
                3 => interlocked_exchange_add(guest, (target, number)),
                _ => interlocked_compare_exchange(guest, (target, number, Number(comparand))),
            };
            prop_assert_eq!(got.unwrap().value, answer);
            prop_assert_eq!(word(&memory), after);
        }
        memory.remove(&AT.saturating_add(short));
        let halt = interlocked_compare_exchange(Guest::new(&mut memory, id), (target, number, Number(comparand)));
        prop_assert!(matches!(halt, Err(Halt::Fault(fault)) if fault.access == Access::Write));
        let mut head: BTreeMap<u32, u8> = (AT..).take(8).map(|at| (at, 0xEE)).collect();
        initialize_slist_head(Guest::new(&mut head, id), (target,)).unwrap();
        prop_assert!(head.values().all(|&byte| byte == 0));
    }
}
