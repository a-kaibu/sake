//! 最小化の、すること・旗・置き場所の答え。メッセージの順は実機の golden で確かめる。

use super::{Act, After, Order, act, minimize_flags, restore_flags};
use crate::cases::User32Case;

/// 最小化していないウィンドウは 2・6・7 だけが最小化し、最小化したウィンドウは 1・9 で戻り、5・6 は何もせず、他は止まる。
#[test]
fn commands_minimize_and_restore() {
    for command in (0..=20).chain([u32::MAX]) {
        let fresh = match command {
            2 => Some(Act::Minimize(Order::Kept, After::Active)),
            6 => Some(Act::Minimize(Order::Lowered, After::Inactive)),
            7 => Some(Act::Minimize(Order::Lowered, After::Active)),
            _ => None,
        };
        assert_eq!(act(false, command), Ok(fresh), "{command}");
        let parked = match command {
            1 | 9 => Ok(Some(Act::Restore)),
            5 | 6 => Ok(Some(Act::Already)),
            _ => Err(User32Case::MinimizedWindow),
        };
        assert_eq!(act(true, command), parked, "{command}");
    }
}

/// 旗は Windows 実機 (guest/minimize.golden) の値。
#[test]
fn the_flags_are_those_of_windows() {
    let words = |flags: super::Flags| [flags.changing, flags.calc, flags.changed];
    assert_eq!(words(minimize_flags(Order::Lowered)), [0x8170, 0x9930, 0x8130]);
    assert_eq!(words(minimize_flags(Order::Kept)), [0x8160, 0x9924, 0x8124]);
    assert_eq!(words(restore_flags(Order::Lowered)), [0x8120, 0x9920, 0x8120]);
    assert_eq!(words(restore_flags(Order::Kept)), [0x8120, 0x9924, 0x8124]);
}
