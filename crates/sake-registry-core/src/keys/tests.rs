use proptest::prelude::*;

use super::*;
use crate::testing::{Machine, USER};

proptest! {
    /// 開いたキーのハンドルは一度だけ閉じられ、予め決まったキーは何度でも閉じられる。
    #[test]
    fn a_key_handle_closes_once(names in prop::collection::vec("[a-c]{1,2}", 1..5), stranger in 1u32..0x8000_0000) {
        let invalid = Ok(Answer::new(WinError::INVALID_HANDLE.number()));
        let done = Ok(Answer::new(0));
        let mut machine = Machine::new();
        let base = machine.base();
        let opened: Vec<Hkey> = names.iter().map(|name| machine.create(base, name, 0).0).collect();
        for key in opened.iter().chain([&USER]) {
            prop_assert_eq!(reg_flush_key(machine.keys(), (*key,)), done);
        }
        for key in &opened {
            prop_assert_eq!(reg_close_key(machine.keys(), (*key,)), done);
            prop_assert_eq!(reg_close_key(machine.keys(), (*key,)), invalid);
            prop_assert_eq!(reg_flush_key(machine.keys(), (*key,)), invalid);
        }
        prop_assert_eq!(reg_close_key(machine.keys(), (Hkey(stranger),)), invalid);
        for _ in 0..2 {
            prop_assert_eq!(reg_close_key(machine.keys(), (USER,)), done);
        }
        prop_assert!(matches!(reg_close_key(machine.keys(), (Hkey(0x8000_0003),)), Err(Halt::Refused(_))));
    }
}
