use proptest::prelude::*;
use sake_core::host::Stream;
use sake_winapi::args::{DataLength, Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::*;
use crate::handles::{FileKey, Handles, Object};

proptest! {
    /// 装置の読み書きは 1、ファイルから読むのは 87、他は無いハンドルも 6。
    #[test]
    fn every_console_function_refuses_by_kind(number in any::<u32>(), stray in any::<u32>()) {
        let mut handles = Handles::default();
        let file = handles.insert(Object::File(FileKey::new(number))).unwrap_or(Handle(stray));
        let output = handles.insert(Object::ConsoleOutput(Stream::Out)).unwrap_or(Handle(stray));
        let closed = Handle(0x1000);
        let state = || Consoled { handles: &handles };
        let failed = |error| Ok(Answer::fail(error, 0));
        for handle in [file, output, closed] {
            let screen = failed(WinError::INVALID_HANDLE);
            prop_assert_eq!(query_screen(state(), (handle, Va::new(0))), screen);
            prop_assert_eq!(change_screen(state(), (handle, Flags(number))), screen);
            prop_assert_eq!(move_cursor(state(), (handle, Number(number))), screen);
            prop_assert_eq!(flush_input(state(), (handle,)), screen);
        }
        let buffer = |handle| (handle, Va::new(0), DataLength(number), Va::new(0), Va::new(0));
        prop_assert_eq!(write_screen(state(), buffer(file)), failed(WinError::INVALID_HANDLE));
        prop_assert_eq!(write_screen(state(), buffer(output)), failed(WinError::INVALID_FUNCTION));
        prop_assert_eq!(read_input(state(), buffer(file)), failed(WinError::INVALID_PARAMETER));
        prop_assert_eq!(read_input(state(), buffer(output)), failed(WinError::INVALID_FUNCTION));
    }
}
