//! acmFormatSuggest の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{AcmHandle, DataLength, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{Portable as _, SuggestedAt};
use sake_winapi::word::Word;
use sake_winapi::step::{Halt, Operation as _, Step};

use super::Suggest;
use crate::answers::{INVALFLAG, INVALPARAM};
use crate::driven::View;
use crate::state::handles::Handles;

/// 元の形式と写す先の番地。
const FROM: u32 = 0x1000;
const TO: u32 = 0x1100;

proptest! {
    #[test]
    fn prop_the_suggestion_answers_for_any_arguments(tag in prop_oneof![Just(1_u16), Just(2), Just(6), Just(0x11), any::<u16>()], rate in prop_oneof![Just(8000_u32), any::<u32>()], from in prop_oneof![Just(0_u32), Just(FROM)], room in 0_u32..80, flags in prop_oneof![(0_u32..16).prop_map(|bits| bits << 16), any::<u32>()], wide in any::<bool>()) {
        let mut memory: BTreeMap<u32, u8> = (FROM..FROM.saturating_add(0x200)).map(|address| (address, 0)).collect();
        for (at, bytes) in [(FROM, tag.to_le_bytes().to_vec()), (FROM.saturating_add(2), 1_u16.to_le_bytes().to_vec()), (FROM.saturating_add(4), rate.to_le_bytes().to_vec()), (FROM.saturating_add(14), 16_u16.to_le_bytes().to_vec())] {
            Guest::sole(&mut memory).write(Va::new(at), &bytes).unwrap();
        }
        let mut handles = Handles::default();
        let width = if wide { Word::Wide } else { Word::Narrow };
        let to = SuggestedAt::from_slot(u64::from(TO), width).unwrap();
        let args = (AcmHandle(0), Va::new(from), to, DataLength(room), Flags(flags));
        match Suggest::start(View { guest: Guest::sole(&mut memory), handles: &mut handles }, args) {
            Ok(Step::Done(answer)) => {
                if flags & !0x00ff_0000 != 0 {
                    prop_assert_eq!(answer.value, INVALFLAG);
                } else if from == 0 {
                    prop_assert_eq!(answer.value, INVALPARAM);
                }
            }
            Ok(Step::Ask(..)) => return Err(TestCaseError::fail("足した駆動部は無い")),
            Err(halt) => prop_assert!(matches!(halt, Halt::Refused(_))),
        }
    }
}
