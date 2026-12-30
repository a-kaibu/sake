//! 装置の知らせの登録と解除の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DeviceNotify, Flags, Hwnd};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::error::WinError;
use sake_winapi::word::{FALSE, TRUE};

use super::{Notices, View, register_device_notification_w, unregister_device_notification};
use crate::testing::{guest_of, memory_at};

const FILTER: u32 = 0x0001_0000;
/// DBT_DEVTYP_DEVICEINTERFACE。
const INTERFACE: u32 = 5;

fn register(notices: &mut Notices, memory: &mut BTreeMap<u32, u8>, filter: u32) -> Result<Answer, Halt> {
    let view = View { notices, guest: guest_of(memory) };
    register_device_notification_w(view, (Hwnd(2), Va::new(filter), Flags(0)))
}

fn unregister(notices: &mut Notices, memory: &mut BTreeMap<u32, u8>, handle: u32) -> Result<Answer, Halt> {
    unregister_device_notification(View { notices, guest: guest_of(memory) }, (DeviceNotify(handle),))
}

proptest! {
    /// 登録ごとに違う 0 でないハンドルを返し、除けるのは一度だけ。
    #[test]
    fn each_registration_has_its_own_handle(count in 1usize..8) {
        let mut notices = Notices::default();
        let mut memory = memory_at(FILTER, &[32, INTERFACE]);
        let mut handles = Vec::new();
        for _ in 0..count {
            let answer = register(&mut notices, &mut memory, FILTER);
            let handle = answer.as_ref().map_or(0, |answer| answer.value);
            prop_assert!(handle != 0 && !handles.contains(&handle));
            prop_assert!(answer == Ok(Answer::fail(WinError::SUCCESS, handle)));
            handles.push(handle);
        }
        for handle in handles {
            prop_assert!(unregister(&mut notices, &mut memory, handle) == Ok(Answer::fail(WinError::SUCCESS, TRUE)));
            prop_assert!(unregister(&mut notices, &mut memory, handle).is_err());
        }
    }

    /// NULL の絞り込みと NULL のハンドルは失敗を返し、登録は増えない。
    #[test]
    fn null_arguments_fail(word in any::<u32>()) {
        let mut notices = Notices::default();
        let mut memory = memory_at(FILTER, &[word]);
        prop_assert!(register(&mut notices, &mut memory, 0) == Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        prop_assert!(unregister(&mut notices, &mut memory, 0) == Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)));
        prop_assert!(notices.count == 0 && notices.given.is_empty());
    }
}
