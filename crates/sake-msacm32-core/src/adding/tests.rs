//! 駆動部を足すことと外すことの性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{AcmHandle, Flags, Hinstance, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{HandleOut, LongPtr};
use sake_winapi::step::{Halt, Operation as _, Step};

use super::{AddA, AddW, Remove};
use crate::answers::{INVALHANDLE, INVALPARAM};
use crate::driven::View;
use crate::state::handles::Handles;

/// HACMDRIVERID を書く番地。
const OUT: u32 = 0x1000;

proptest! {
    #[test]
    fn prop_the_driver_additions_answer_for_any_arguments(out in prop_oneof![Just(0_u32), Just(OUT)], instance in any::<u32>(), procedure in any::<u32>(), priority in prop_oneof![Just(0_u32), any::<u32>()], flags in prop_oneof![0_u32..16, any::<u32>()], handle in any::<u32>()) {
        let mut memory: BTreeMap<u32, u8> = (OUT..OUT.saturating_add(4)).map(|address| (address, 0)).collect();
        let mut handles = Handles::default();
        let args = (HandleOut::narrow(Va::new(out)), Hinstance(instance), LongPtr(u64::from(procedure)), Number(priority), Flags(flags));
        let ansi = AddA::start(View { guest: Guest::sole(&mut memory), handles: &mut handles }, args);
        let wide = AddW::start(View { guest: Guest::sole(&mut memory), handles: &mut handles }, args);
        for step in [ansi, wide] {
            match step {
                Ok(Step::Done(answer)) => prop_assert!(out != 0 || answer.value == INVALPARAM),
                Ok(Step::Ask(..)) => prop_assert!(procedure != 0 && instance != 0 && priority == 0),
                Err(halt) => prop_assert!(matches!(halt, Halt::Refused(_))),
            }
        }
        let removed = Remove::start(View { guest: Guest::sole(&mut memory), handles: &mut handles }, (AcmHandle(handle), Flags(0)));
        match removed {
            Ok(Step::Done(answer)) => prop_assert_eq!(answer.value, INVALHANDLE),
            Ok(Step::Ask(..)) => return Err(TestCaseError::fail("足していない駆動部は外せない")),
            Err(halt) => prop_assert!(matches!(halt, Halt::Refused(_))),
        }
    }
}
