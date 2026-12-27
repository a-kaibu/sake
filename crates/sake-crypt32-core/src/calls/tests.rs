use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Flags};
use sake_winapi::guest::{Guest, Va};

use super::{Strings, binary_to_string_a, string_to_binary_a};
use crate::{BASE64, NO_CRLF};

const DATA: u32 = 0x1000;
const TEXT: u32 = 0x2000;
const LENGTH: u32 = 0x3000;
const OUT: u32 = 0x4000;

fn state(memory: &mut BTreeMap<u32, u8>) -> Strings<'_> {
    Strings { guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))), code_page: CodePage::Western }
}

fn word(memory: &BTreeMap<u32, u8>, at: u32) -> u32 {
    u32::from_le_bytes(core::array::from_fn(|index| match u32::try_from(index).ok().and_then(|index| memory.get(&at.saturating_add(index))) {
        Some(byte) => *byte,
        None => 0,
    }))
}

proptest! {
    #[test]
    fn base64_round_trips(data in prop::collection::vec(any::<u8>(), 1..200), breaks in any::<bool>()) {
        let mut memory: BTreeMap<u32, u8> = (DATA..OUT.saturating_add(0x1000)).map(|at| (at, 0)).collect();
        for (at, &byte) in (DATA..).zip(&data) {
            memory.insert(at, byte);
        }
        for (at, byte) in (LENGTH..).zip(0x1000u32.to_le_bytes()) {
            memory.insert(at, byte);
        }
        let flags = Flags(if breaks { BASE64 } else { BASE64 | NO_CRLF });
        let Ok(length) = u32::try_from(data.len()) else { return Err(TestCaseError::fail("長さ")) };
        let size = DataLength(length);
        let written = binary_to_string_a(state(&mut memory), (Va::new(DATA), size, flags, Va::new(TEXT), Va::new(LENGTH)));
        prop_assert!(written.is_ok_and(|answer| answer.value == 1));
        let chars = word(&memory, LENGTH);
        for (at, byte) in (LENGTH..).zip(0x1000u32.to_le_bytes()) {
            memory.insert(at, byte);
        }
        let read = string_to_binary_a(state(&mut memory), (Va::new(TEXT), DataLength(chars), Flags(BASE64), Va::new(OUT), Va::new(LENGTH), Va::new(0), Va::new(0)));
        prop_assert!(read.is_ok_and(|answer| answer.value == 1));
        prop_assert_eq!(word(&memory, LENGTH), size.0);
        let back: Vec<u8> = (OUT..).take(data.len()).filter_map(|at| memory.get(&at).copied()).collect();
        prop_assert_eq!(back, data);
    }
}
