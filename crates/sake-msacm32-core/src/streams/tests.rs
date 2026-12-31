//! 流れの関数の性質: どの番地と旗とハンドルでも、答えるか断るかする。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{AcmHandle, DataLength, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::StreamHeaderAt;
use sake_winapi::step::{Operation as _, Step};

use super::headers::{Convert, Prepare, Unprepare};
use super::{Close, Size, View};
use crate::answers::INVALHANDLE;
use crate::state::handles::Handles;

/// 頭の番地。
const HEAD: u32 = 0x1000;

proptest! {
    #[test]
    fn prop_the_stream_calls_answer_for_any_handle(handle in any::<u32>(), at in prop_oneof![Just(0_u32), Just(HEAD)], flags in prop_oneof![Just(0_u32), Just(1), any::<u32>()], status in any::<u32>()) {
        let mut memory: BTreeMap<u32, u8> = (HEAD..HEAD.saturating_add(84)).map(|address| (address, 0)).collect();
        Guest::sole(&mut memory).write(Va::new(HEAD.saturating_add(4)), &status.to_le_bytes()).unwrap();
        let mut handles = Handles::default();
        macro_rules! turn {
            ($operation:ty, $args:expr) => {
                <$operation>::start(View { guest: Guest::sole(&mut memory), handles: &mut handles }, $args).unwrap()
            };
        }
        let (handle, flags) = (AcmHandle(handle), Flags(flags));
        for step in [turn!(Close, (handle, flags)), turn!(Prepare, (handle, StreamHeaderAt::narrow(Va::new(at)), flags)), turn!(Unprepare, (handle, StreamHeaderAt::narrow(Va::new(at)), flags)), turn!(Convert, (handle, StreamHeaderAt::narrow(Va::new(at)), flags))] {
            prop_assert!(matches!(step, Step::Done(answer) if answer.value == INVALHANDLE && answer.error.is_none()));
        }
        let sized = turn!(Size, (handle, DataLength(1), Va::new(at), flags));
        let expected = if at == 0 { 11 } else { INVALHANDLE };
        let refused = matches!(sized, Step::Done(answer) if answer.value == expected);
        prop_assert!(refused);
    }
}
