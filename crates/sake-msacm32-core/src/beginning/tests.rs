//! acmStreamOpen の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{AcmHandle, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{HandleOut, LongPtr};
use sake_winapi::step::{Halt, Operation as _, Step};

use super::{Open, built_in};
use crate::answers::{INVALPARAM, NOERROR};
use crate::driven::View;
use crate::drivers::OpenArgs;
use crate::state::handles::Handles;

/// HACMSTREAM を書く番地と、二つの形式の番地。
const OUT: u32 = 0x1000;
const FROM: u32 = 0x1100;
const TO: u32 = 0x1200;

fn memory(tags: (u16, u16), rate: u32) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (OUT..OUT.saturating_add(0x300)).map(|address| (address, 0)).collect();
    for (at, tag) in [(FROM, tags.0), (TO, tags.1)] {
        let mut bytes = Vec::new();
        bytes.extend(tag.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(rate.to_le_bytes());
        bytes.extend(rate.saturating_mul(2).to_le_bytes());
        bytes.extend(2_u16.to_le_bytes());
        bytes.extend(16_u16.to_le_bytes());
        Guest::sole(&mut memory).write(Va::new(at), &bytes).unwrap();
    }
    memory
}

proptest! {
    #[test]
    fn prop_the_stream_open_answers_for_any_arguments(tags in (prop_oneof![Just(1_u16), any::<u16>()], prop_oneof![Just(1_u16), any::<u16>()]), rate in prop_oneof![Just(8000_u32), any::<u32>()], out in prop_oneof![Just(0_u32), Just(OUT)], flags in prop_oneof![0_u32..8, any::<u32>()]) {
        let mut memory = memory(tags, rate);
        let mut handles = Handles::default();
        let args = (HandleOut::narrow(Va::new(out)), AcmHandle(0), Va::new(FROM), Va::new(TO), Va::new(0), LongPtr(0), LongPtr(0), Flags(flags));
        match Open::start(View { guest: Guest::sole(&mut memory), handles: &mut handles }, args) {
            Ok(Step::Done(answer)) => {
                prop_assert!(out != 0 || flags & 1 != 0 || answer.value != NOERROR);
                let [made] = Guest::sole(&mut memory).words::<1>(Va::new(OUT)).unwrap();
                prop_assert_eq!(made != 0, out != 0 && flags & 1 == 0 && answer.value == NOERROR);
            }
            Ok(Step::Ask(..)) => return Err(TestCaseError::fail("足した駆動部は無い")),
            Err(halt) => prop_assert!(matches!(halt, Halt::Refused(_))),
        }
        let direct = OpenArgs { out: HandleOut::narrow(Va::new(OUT)), driver: 0, from: FROM, to: TO, filter: 0, callback: 0, instance: 0, flags: 2 };
        if let Ok(answer) = built_in(View { guest: Guest::sole(&mut memory), handles: &mut handles }, direct) {
            prop_assert!(answer.value != NOERROR && answer.value != INVALPARAM);
        }
    }
}
