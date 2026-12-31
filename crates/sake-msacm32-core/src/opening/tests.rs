//! 駆動部を開くことと閉じることの性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{AcmHandle, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Operation as _, Step};

use super::{Close, Open};
use crate::answers::{INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR};
use crate::driven::View;
use crate::state::handles::Handles;

/// HACMDRIVER を書く番地。
const OUT: u32 = 0x1000;

proptest! {
    #[test]
    fn prop_the_driver_calls_answer_for_any_handle(id in prop_oneof![0_u32..0x40, any::<u32>()], out in prop_oneof![Just(0_u32), Just(OUT)], flags in prop_oneof![Just(0_u32), any::<u32>()]) {
        let mut memory: BTreeMap<u32, u8> = (OUT..OUT.saturating_add(4)).map(|address| (address, 0xcc)).collect();
        let mut handles = Handles::default();
        let opened = Open::start(View { guest: Guest::sole(&mut memory), handles: &mut handles }, (HandleOut::narrow(Va::new(out)), AcmHandle(id), Flags(flags))).unwrap();
        let Step::Done(opened) = opened else { return Err(TestCaseError::fail("足した駆動部は無い")) };
        let [handle] = Guest::sole(&mut memory).words::<1>(Va::new(OUT)).unwrap();
        if out == 0 {
            prop_assert_eq!(opened.value, INVALPARAM);
        } else if flags != 0 {
            prop_assert_eq!((opened.value, handle), (INVALFLAG, 0));
        } else {
            prop_assert_eq!(opened.value == NOERROR, handle != 0);
        }
        let closed = Close::start(View { guest: Guest::sole(&mut memory), handles: &mut handles }, (AcmHandle(handle), Flags(0))).unwrap();
        let expected = if out != 0 && opened.value == NOERROR { NOERROR } else { INVALHANDLE };
        let answered = matches!(closed, Step::Done(answer) if answer.value == expected);
        prop_assert!(answered);
        prop_assert!(handles.open.is_empty());
    }
}
