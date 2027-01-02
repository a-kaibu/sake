use proptest::prelude::*;
use sake_winapi::args::{DataLength, Number};
use sake_winapi::guest::{Guest, Va};

use super::{Records, fill_console_output, peek_console_input, read_console_input, write_console_input};
use crate::handles::{Handle, Handles, Object};
use crate::testing::Bytes;

const OUT: u32 = 0x2_0000;

proptest! {
    /// 数の受け取り先は断る前に書く: 読みと覗きは 0、埋めは長さ (NULL のハンドルは 0)、記録の書き込みは NULL のハンドルだけ 0。
    #[test]
    fn counts_are_written_before_refusing(length in any::<u32>(), null in any::<bool>(), kept in any::<u32>()) {
        let mut handles = Handles::default();
        let output = handles.insert(Object::Null).unwrap_or(Handle(1));
        let handle = if null { Handle(0) } else { output };
        let seen = |write: &dyn Fn(Records<'_>) -> u32| {
            let mut memory = Bytes::default();
            let mut guest = Guest::sole(&mut memory);
            guest.write(Va::new(OUT), &kept.to_le_bytes()).unwrap();
            let answer = write(Records { handles: &handles, guest });
            (answer, Guest::sole(&mut memory).read::<4>(Va::new(OUT)).ok().map(u32::from_le_bytes))
        };
        let read = (handle, Va::new(0), DataLength(length), Va::new(OUT));
        prop_assert_eq!(seen(&|state| read_console_input(state, read).unwrap().value), (0, Some(0)));
        prop_assert_eq!(seen(&|state| peek_console_input(state, read).unwrap().value), (0, Some(0)));
        prop_assert_eq!(seen(&|state| write_console_input(state, read).unwrap().value), (0, Some(if null { 0 } else { kept })));
        let fill = (handle, Number(0), DataLength(length), Number(0), Va::new(OUT));
        prop_assert_eq!(seen(&|state| fill_console_output(state, fill).unwrap().value), (0, Some(if null { 0 } else { length })));
    }
}
