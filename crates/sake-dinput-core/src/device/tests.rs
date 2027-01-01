use proptest::prelude::*;
use sake_input_core::dinput::layout::Layout;
use sake_winapi::args::Hwnd;

use super::{DI_OK, DIERR_ACQUIRED, Device, Front, Level};

/// 協調レベルのウィンドウが前面にある様子。
fn front(window: u32) -> Front {
    Front { hwnd: Some(Hwnd(window)), losses: Some(0) }
}

proptest! {
    /// 排他と答えるのは DISCL_EXCLUSIVE の協調レベルだけで、排他の取得もウィンドウに結び付く。
    #[test]
    fn only_the_exclusive_level_is_exclusive(window in 1_u32..8, exclusive: bool) {
        let mut device = Device::NEW;
        let level = if exclusive { Level::Exclusive(Hwnd(window)) } else { Level::Foreground(Hwnd(window)) };
        prop_assert_eq!(device.set_level(front(window), level), DI_OK);
        prop_assert_eq!(device.exclusive(), exclusive);
        prop_assert_eq!(device.window(), Some(Hwnd(window)));
    }

    /// 据える操作は、取得していなければ通り、取得していれば何も変えない。
    #[test]
    fn settings_are_fixed_while_acquired(window in 1_u32..8, size: u32, absolute: bool, foreground: bool) {
        let mut device = Device::NEW;
        let level = if foreground { Level::Foreground(Hwnd(window)) } else { Level::Background };
        prop_assert_eq!(device.set_level(front(window), level), DI_OK);
        prop_assert_eq!(device.set_format(front(window), Layout::Mouse), DI_OK);
        prop_assert!(!device.holds(front(window)));
        prop_assert_eq!(device.watched(), None);
        prop_assert_eq!(device.set_buffer(front(window), size), DI_OK);
        prop_assert_eq!(device.set_absolute(front(window), absolute, DI_OK), DI_OK);
        prop_assert_eq!(device.set_event(front(window), None), DI_OK);
        prop_assert_eq!(device.acquire(front(window), 0).result, DI_OK);
        prop_assert!(device.holds(front(window)));
        prop_assert_eq!(device.watched(), foreground.then_some((Hwnd(window), 0)));
        let before = device;
        prop_assert_eq!(device.set_buffer(front(window), 1), DIERR_ACQUIRED);
        prop_assert_eq!(device.set_absolute(front(window), !absolute, DI_OK), DIERR_ACQUIRED);
        prop_assert_eq!(device.set_event(front(window), None), DIERR_ACQUIRED);
        prop_assert_eq!(device, before);
    }
}
