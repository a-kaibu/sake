//! 名前の入れ物の大きさの境を、偽のメモリで確かめる。

use proptest::prelude::*;
use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};

use super::*;
use crate::address::calls::tests::{memory, process};

proptest! {
    /// 名前と終わりの 0 が入れば 0 を答えて書き、入らなければ WSAEFAULT で何も書かない。W は 2 バイトずつ。
    #[test]
    fn the_name_fits_or_nothing_is_written(wide in any::<bool>(), length in any::<u32>(), started in 0_u32..2) {
        let mut memory = memory(0x100, 64);
        let state = Asking { started, host: b"SAKE", guest: Guest::new(&mut memory, process()) };
        let args = (Va::new(0x100), Number(length));
        let answer = if wide { get_host_name_w(state, args) } else { gethostname(state, args) };
        let written = [0x100_u32, 0x101, 0x102].map(|at| memory.get(&at).copied());
        if started == 0 {
            prop_assert_eq!(answer, Ok(Answer::fail(WinError::WSA_NOT_INITIALISED, SOCKET_ERROR)));
        } else if i32::try_from(length).is_ok_and(|length| length > 4) {
            prop_assert_eq!(answer, Ok(Answer::fail(WinError::SUCCESS, 0)));
            prop_assert_eq!(written, [Some(b'S'), Some(if wide { 0 } else { b'A' }), Some(if wide { b'A' } else { b'K' })]);
            return Ok(());
        } else {
            prop_assert_eq!(answer, Ok(Answer::fail(WinError::WSA_FAULT, SOCKET_ERROR)));
        }
        prop_assert_eq!(written, [Some(0xCC); 3]);
    }
}
