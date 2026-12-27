use proptest::prelude::*;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{interlocked_flush_slist, interlocked_pop_entry_slist, interlocked_push_entry_slist, query_depth_slist};
use crate::testing::process;

const HEAD: u32 = 0x1000;
const ENTRY: u32 = 0x2000;

/// 頭と、16 バイトずつ離れた項目のメモリ。
fn memory(entries: u32) -> BTreeMap<u32, u8> {
    let head = (HEAD..).take(8);
    let entries = (0..entries).flat_map(|index| (ENTRY.saturating_add(index.saturating_mul(16))..).take(4));
    head.chain(entries).map(|at| (at, 0)).collect()
}

proptest! {
    #[test]
    fn a_list_returns_entries_last_in_first_out(count in 1u32..12, popped in 0u32..14) {
        let (_kernel, id) = process();
        let mut memory = memory(count);
        let head = Va::new(HEAD);
        let addresses: Vec<u32> = (0..count).map(|index| ENTRY.saturating_add(index.saturating_mul(16))).collect();
        let mut previous = 0;
        for &address in &addresses {
            let answer = interlocked_push_entry_slist(Guest::new(&mut memory, id), (head, Va::new(address))).unwrap();
            prop_assert_eq!(answer.value, previous);
            previous = address;
        }
        prop_assert_eq!(query_depth_slist(Guest::new(&mut memory, id), (head,)).unwrap().value, count);
        let mut left = addresses.clone();
        for _ in 0..popped {
            let answer = interlocked_pop_entry_slist(Guest::new(&mut memory, id), (head,)).unwrap();
            prop_assert_eq!(answer.value, left.pop().absent(Absent::PastEnd, 0));
        }
        let first = interlocked_flush_slist(Guest::new(&mut memory, id), (head,)).unwrap();
        prop_assert_eq!(first.value, left.last().copied().absent(Absent::PastEnd, 0));
        prop_assert_eq!(query_depth_slist(Guest::new(&mut memory, id), (head,)).unwrap().value, 0);
    }

    #[test]
    fn a_head_that_cannot_be_read_faults(hole in 0u32..8) {
        let (_kernel, id) = process();
        let mut memory = memory(1);
        memory.remove(&HEAD.saturating_add(hole));
        let halt = query_depth_slist(Guest::new(&mut memory, id), (Va::new(HEAD),));
        prop_assert!(matches!(halt, Err(Halt::Fault(_))));
    }
}
