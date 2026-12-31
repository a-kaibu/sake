use proptest::prelude::*;
use sake_kernel32_core::handles::{Handles, Object};
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::{Capacity, Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Adjusting, NO_SUCH_PRIVILEGE, NOT_ALL_ASSIGNED, adjust_token_privileges, lookup_privilege_value_a, lookup_privilege_value_w};
use crate::privilege::{NAMES, held, number};
use crate::token::{Kind, Rights};

const NONE: Va = Va::new(0);
const NAME: Va = Va::new(0x100);
const LUID: Va = Va::new(0x80);
const STATE: Va = Va::new(0x200);

proptest! {
    /// 特権の名前は大文字と小文字によらず番号になり、他の名前は 0 の番号を書いて失敗する。
    #[test]
    fn a_name_and_its_number_go_together(name in prop_oneof![prop::sample::select(NAMES.to_vec()).prop_map(str::to_owned), "[a-zA-Z]{0,80}"], lower: bool, wide: bool) {
        let mut heap = SoleHeap::new();
        let name = if lower { name.to_ascii_lowercase() } else { name };
        let units: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let bytes: Vec<u8> = if wide { units.iter().flat_map(|unit| unit.to_le_bytes()).collect() } else { [name.as_bytes(), &[0]].concat() };
        heap.guest().write(NAME, &bytes).unwrap();
        let call = if wide { lookup_privilege_value_w } else { lookup_privilege_value_a };
        let done = call(heap.guest(), (NONE, NAME, LUID)).unwrap();
        let found = number(&name.encode_utf16().collect::<Vec<u16>>());
        prop_assert_eq!(done, if found.is_some() { Answer::fail(WinError::SUCCESS, 1) } else { Answer::fail(NO_SUCH_PRIVILEGE, 0) });
        prop_assert_eq!(heap.guest().words(LUID), Ok([found.unwrap_or(0), 0]));
        prop_assert!(matches!(call(heap.guest(), (NAME, NAME, LUID)), Err(Halt::Refused(_))));
    }

    /// 変える権利のあるトークンだけが変えられ、全て持つときだけ最後のエラーが 0 になる。
    #[test]
    fn only_held_privileges_are_all_assigned(numbers in prop::collection::vec(2u32..37, 0..6), attributes in prop::sample::select(vec![0u32, 2]), rights in prop::sample::select(vec![0x8u32, 0x28]), elevated: bool) {
        let mut heap = SoleHeap::new();
        let mut handles = Handles::default();
        let token = handles.insert(Object::Token(Rights::granted(rights), Kind::Primary)).unwrap();
        let entries: Vec<u32> = numbers.iter().flat_map(|number| [*number, 0, attributes]).collect();
        heap.guest().write_words(STATE, &[u32::try_from(numbers.len()).unwrap()]).unwrap();
        heap.guest().write_words(STATE.wrapping_add(4), &entries).unwrap();
        let mut call = |token| adjust_token_privileges(Adjusting { guest: heap.guest(), handles: &handles, elevated }, (token, Flags(0), STATE, Capacity(0), NONE, NONE));
        prop_assert_eq!(call(Handle(0)), Ok(Answer::fail(WinError::INVALID_HANDLE, 0)));
        let done = call(token);
        if rights == 0x8 {
            prop_assert_eq!(done, Ok(Answer::fail(WinError::ACCESS_DENIED, 0)));
            return Ok(());
        }
        match numbers.iter().map(|number| held(*number, elevated)).collect::<Option<Vec<bool>>>() {
            None => prop_assert!(matches!(done, Err(Halt::Refused(_)))),
            Some(held) => prop_assert_eq!(done, Ok(Answer::fail(if held.iter().all(|held| *held) { WinError::SUCCESS } else { NOT_ALL_ASSIGNED }, 1))),
        }
    }
}
