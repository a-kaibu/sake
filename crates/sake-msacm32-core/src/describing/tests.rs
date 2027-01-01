//! 説明の関数の性質。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_winapi::args::{AcmHandle, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::DriverDetailsAt;
use sake_winapi::step::{Halt, Operation as _, Step};

use super::{Described, DetailsA, DetailsW, TagA, TagW, hand};
use crate::state::handles::Handles;

/// 説明を書く番地と、そこの大きさ。
const OUT: u32 = 0x1000;
const ROOM: u32 = 0x800;

fn memory() -> BTreeMap<u32, u8> {
    (OUT..OUT.saturating_add(ROOM)).map(|address| (address, 0)).collect()
}

proptest! {
    #[test]
    fn prop_the_descriptions_answer_for_any_handle(handle in prop_oneof![Just(0_u32), 0_u32..0x40, any::<u32>()], out in prop_oneof![Just(0_u32), Just(OUT)], size in prop_oneof![Just(0_u32), 0_u32..0x800], index in 0_u32..12, tag in 0_u32..0x60, flags in 0_u32..4) {
        let mut memory = memory();
        for (at, word) in [(0, size), (4, index), (8, tag)] {
            Guest::sole(&mut memory).write(Va::new(OUT.saturating_add(at)), &word.to_le_bytes()).unwrap();
        }
        let mut handles = Handles::default();
        macro_rules! turn {
            ($operation:ty, $out:expr) => {
                <$operation>::start(Described { guest: Guest::sole(&mut memory), handles: &mut handles, code_page: CodePage::Western, icon: 7 }, (AcmHandle(handle), $out, Flags(flags)))
            };
        }
        for step in [turn!(DetailsA, DriverDetailsAt::narrow(Va::new(out))), turn!(DetailsW, DriverDetailsAt::narrow(Va::new(out))), turn!(TagA, Va::new(out)), turn!(TagW, Va::new(out))] {
            match step {
                Ok(Step::Done(answer)) => prop_assert!(answer.value <= 0x200),
                Ok(Step::Ask(..)) => return Err(TestCaseError::fail("足した駆動部は無い")),
                Err(halt) => prop_assert!(matches!(halt, Halt::Refused(_))),
            }
        }
    }

    #[test]
    fn prop_the_description_is_cut_to_the_callers_size(told in prop::collection::vec(any::<u8>(), 0..64), size in 0_u32..80, wide in any::<bool>()) {
        let mut memory = memory();
        let kind = if wide { Encoding::Wide } else { Encoding::Ansi };
        let value = hand(&mut Guest::sole(&mut memory), Va::new(OUT), told.clone(), size, kind).unwrap();
        prop_assert_eq!(value, u32::from(wide && size < 28));
        let written = told.len().min(sake_num::host_len(size));
        let kept = memory.range(OUT..).take(written).map(|(_, byte)| *byte).collect::<Vec<_>>();
        prop_assert_eq!(kept.as_slice(), told.get(..written).unwrap());
    }
}
