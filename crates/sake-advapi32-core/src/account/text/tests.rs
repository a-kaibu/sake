use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{name_at, this_machine};
use crate::account::MACHINE_NAME;

const AT: Va = Va::new(0x100);

fn chars() -> impl Strategy<Value = Encoding> {
    prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)]
}

proptest! {
    /// 書いた文字は読み返せ、上限より長い文字は無い。
    #[test]
    fn a_text_is_read_back(chars in chars(), text in "[ -~]{0,40}", long in 1020usize..1030) {
        let mut heap = SoleHeap::new();
        heap.guest().write(AT, &chars.spelled(&text)).unwrap();
        prop_assert_eq!(name_at(chars, &mut heap.guest(), AT), Ok(Some(text)));
        let long = "a".repeat(long);
        heap.guest().write(AT, &chars.spelled(&long)).unwrap();
        let read = name_at(chars, &mut heap.guest(), AT).unwrap();
        prop_assert_eq!(read, (long.len() < 1024).then_some(long));
    }

    /// NULL と空はそのままこの機械、名前で指せば最後のエラーが変わり、他の名前は扱わない。
    #[test]
    fn only_this_machine_is_asked(chars in chars(), other in "[a-z]{0,6}", slashes: bool, upper: bool) {
        let mut heap = SoleHeap::new();
        prop_assert_eq!(this_machine(chars, &mut heap, Va::new(0)), Ok(()));
        heap.guest().write(AT, &chars.spelled(&other)).unwrap();
        let done = this_machine(chars, &mut heap, AT);
        if other.is_empty() {
            prop_assert_eq!(done, Ok(()));
        } else if !other.eq_ignore_ascii_case(MACHINE_NAME) {
            prop_assert!(matches!(done, Err(Halt::Refused(_))));
        }
        prop_assert!(heap.error.is_none() || other.eq_ignore_ascii_case(MACHINE_NAME));
        let name = if upper { MACHINE_NAME.to_owned() } else { MACHINE_NAME.to_ascii_lowercase() };
        heap.guest().write(AT, &chars.spelled(&if slashes { format!("\\\\{name}") } else { name })).unwrap();
        prop_assert_eq!(this_machine(chars, &mut heap, AT), Ok(()));
        prop_assert_eq!(heap.error, Some(WinError::ENVVAR_NOT_FOUND));
    }
}
