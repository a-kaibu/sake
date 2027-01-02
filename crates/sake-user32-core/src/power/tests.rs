//! 電源の知らせの性質。

use proptest::prelude::*;
use sake_winapi::args::{Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Ptr;
use sake_winapi::word::{FALSE, TRUE};

use super::{Data, Registrations, Setting, View, register, unregister};
use crate::testing::{guest_of, memory_at, windows_of};

const WINDOW: Handle = Handle(2);

fn settings() -> impl Strategy<Value = Setting> {
    prop::sample::select(Setting::ALL.to_vec())
}

/// `setting` の GUID を 0x100 に置いたメモリ。
fn holding(setting: Setting) -> sake_ordered::BTreeMap<u32, u8> {
    let mut memory = memory_at(0x100, &[]);
    for (byte, at) in setting.guid().into_iter().zip(0x100..) {
        memory.insert(at, byte);
    }
    memory
}

proptest! {
    /// どの設定も GUID から引け、GUID でないバイト列は引けない。
    #[test]
    fn every_setting_is_found_by_its_guid(setting in settings(), other in any::<[u8; 16]>()) {
        prop_assert_eq!(Setting::of(setting.guid()), Some(setting));
        prop_assert!(Setting::of(other).is_none_or(|found| found.guid() == other));
    }

    /// 電池・ふた・退席の他は値を持つ。
    #[test]
    fn only_the_absent_hardware_is_silent(setting in settings()) {
        prop_assert_eq!(setting.value().is_none(), matches!(setting, Setting::Battery | Setting::Lid | Setting::Awaymode));
    }

    /// 中身は GUID、値のバイト数、値の順。
    #[test]
    fn the_message_holds_the_guid_the_length_and_the_value(setting in settings()) {
        let want = setting.value().map(|data| {
            let data = match data { Data::Word(word) => word.to_le_bytes().to_vec(), Data::Guid(guid) => guid.to_vec() };
            [setting.guid().to_vec(), u32::try_from(data.len()).unwrap_or(0).to_le_bytes().to_vec(), data].concat()
        });
        prop_assert_eq!(setting.message(), want);
    }

    /// ウィンドウを受け手にした、値のある設定の登録だけが知らせを積み、ハンドルはどれも違う。
    #[test]
    fn a_registered_window_is_told_the_value(setting in settings(), known in any::<bool>(), flags in 0..8u32) {
        prop_assume!(flags != 1 && flags != 2);
        let windows = windows_of(&[(sake_winapi::args::Hwnd(WINDOW.0), 1)]);
        let (mut registrations, mut told) = (Registrations::default(), Vec::new());
        let mut memory = holding(setting);
        let recipient = if known { WINDOW } else { Handle(0x1234) };
        let mut handles = Vec::new();
        for _ in 0..2 {
            let view = View { registrations: &mut registrations, windows: &windows, guest: guest_of(&mut memory), told: &mut told };
            let answer = register(view, (recipient, Ptr::new(0x100), Number(flags)));
            let want = if flags == 0 { WinError::SUCCESS } else { WinError::INVALID_PARAMETER };
            let right = matches!(&answer, Ok(answer) if (answer.value != 0) == (flags == 0) && answer.error == Some(want));
            prop_assert!(right);
            handles.extend(answer.ok().map(|answer| answer.value).filter(|handle| *handle != 0));
        }
        prop_assert!(handles.windows(2).all(|pair| pair.first() != pair.last()));
        let sent = flags == 0 && known && setting.value().is_some();
        prop_assert_eq!(told.len(), if sent { 2 } else { 0 });
    }

    /// 登録は一度だけ外せて、NULL はエラーになる。
    #[test]
    fn a_registration_is_removed_once(setting in settings()) {
        let windows = windows_of(&[]);
        let (mut registrations, mut told) = (Registrations::default(), Vec::new());
        let mut memory = holding(setting);
        let view = View { registrations: &mut registrations, windows: &windows, guest: guest_of(&mut memory), told: &mut told };
        let made = register(view, (Handle(0), Ptr::new(0x100), Number(0))).map(|answer| answer.value);
        let handle = Handle(made.map_err(|_| TestCaseError::fail("register"))?);
        for (named, want) in [(handle, Some(TRUE)), (handle, None), (Handle(0), Some(FALSE))] {
            prop_assert_eq!(unregister(&mut registrations, (named,)).ok().map(|answer| answer.value), want);
        }
    }
}
