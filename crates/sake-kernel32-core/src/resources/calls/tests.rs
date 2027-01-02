//! 資源の関数を偽のイメージとメモリで呼ぶ。

use crate::resources::calls::NotModule;
use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_pe::{Data, Key, Resources};
use sake_winapi::args::{Hglobal, Hinstance, Hrsrc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Images, Modules, find_resource_a, find_resource_ex_a, find_resource_ex_w, find_resource_w, free_resource, load_resource, lock_resource, lookup, sizeof_resource};
use crate::codepage::CodePage;
use crate::resources::Wanted;
use crate::resources::names::{Hash, ascii_key, key_at};
use crate::testing::Bytes;

const BASE: u32 = 0x40_0000;
/// 番号の引数 (上の 16 ビットが 0) にならない番地。
const NAME: u32 = 0x2_0000;

struct State {
    memory: Bytes,
    resources: Resources,
}

impl Images for State {
    fn image_base(&self) -> u32 {
        BASE
    }

    fn code_page(&self) -> CodePage {
        CodePage::Japanese
    }

    fn resources_of(&self, module: u32) -> Result<Option<&Resources>, NotModule> {
        if module == BASE { Ok(Some(&self.resources)) } else { Err(NotModule) }
    }
}

impl Modules for State {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }
}

/// 種類 10、名前 7 の資源が一つあるイメージ。
fn state(data: Data) -> State {
    let resources = Resources::of(std::iter::once(((Key::Id(10), Key::Id(7)), vec![data])).collect());
    State { memory: Bytes::default(), resources }
}

proptest! {
    #[test]
    fn a_found_leaf_is_read_at_its_offset(entry in 0_u32..0x1000, rva in 0_u32..0x10_0000, size in any::<u32>(), language in any::<u16>()) {
        let mut state = state(Data { entry, rva, size, language });
        let info = Hrsrc(BASE.saturating_add(entry));
        let found = find_resource_a(&mut state, (Hinstance(0), Va::new(7), Va::new(10)));
        prop_assert_eq!(found, Ok(Answer::new(info.0)));
        prop_assert_eq!(load_resource(&state, (Hinstance(0), info)), Ok(Answer::new(BASE.saturating_add(rva))));
        prop_assert_eq!(sizeof_resource(&state, (Hinstance(BASE), info)), Ok(Answer::new(size)));
    }

    #[test]
    fn the_names_give_the_same_leaf_in_every_form(entry in 0_u32..0x1000) {
        let mut state = state(Data { entry, rva: 0, size: 0, language: 0 });
        state.memory.put(NAME, b"#7\0");
        state.memory.put(NAME.saturating_add(8), b"#\x001\x000\x00\0\0");
        let found = Ok(Answer::new(BASE.saturating_add(entry)));
        let number = Number(0);
        prop_assert_eq!(find_resource_ex_a(&mut state, (Hinstance(0), Va::new(10), Va::new(NAME), number)), found);
        prop_assert_eq!(find_resource_w(&mut state, (Hinstance(0), Va::new(7), Va::new(NAME.saturating_add(8)))), found);
        prop_assert_eq!(find_resource_ex_w(&mut state, (Hinstance(0), Va::new(10), Va::new(7), number)), found);
    }

    #[test]
    fn an_unreadable_name_is_an_invalid_parameter(at in 0x1_0000_u32..0x1_8000) {
        let mut state = state(Data { entry: 0, rva: 0, size: 0, language: 0 });
        let answer = find_resource_a(&mut state, (Hinstance(0), Va::new(at), Va::new(10)));
        prop_assert_eq!(answer, Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
    }

    #[test]
    fn a_missing_key_says_which_part_is_missing(kind in 11_u16..100, name in 8_u16..100) {
        let state = state(Data { entry: 0, rva: 0, size: 0, language: 0 });
        let missing_kind = lookup(&state, 0, (&Key::Id(kind), &Key::Id(7)), Wanted(0));
        prop_assert_eq!(missing_kind, Ok(Err(WinError::RESOURCE_TYPE_NOT_FOUND)));
        let missing_name = lookup(&state, 0, (&Key::Id(10), &Key::Id(name)), Wanted(0));
        prop_assert_eq!(missing_name, Ok(Err(WinError::RESOURCE_NAME_NOT_FOUND)));
    }

    #[test]
    fn a_leaf_of_no_module_is_refused(info in 0x1000_u32..0x2000) {
        let state = state(Data { entry: 0, rva: 0, size: 0, language: 0 });
        let loaded = load_resource(&state, (Hinstance(0), Hrsrc(info)));
        prop_assert!(matches!(loaded, Err(Halt::Refused(_))));
        let null = load_resource(&state, (Hinstance(0), Hrsrc(0)));
        prop_assert_eq!(null, Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
    }

    #[test]
    fn names_are_folded_and_numbers_read(text in "[a-z]{1,8}", id in any::<u16>()) {
        let upper: Vec<u16> = text.to_ascii_uppercase().encode_utf16().collect();
        prop_assert_eq!(ascii_key(text.as_bytes(), Hash::Number), Ok(Key::Name(upper)));
        prop_assert_eq!(ascii_key(format!("#{id}").as_bytes(), Hash::Number), Ok(Key::Id(id)));
        let refused = ascii_key(b"#1", Hash::Refuse);
        prop_assert!(refused.is_err());
    }

    #[test]
    fn a_name_that_does_not_end_is_refused(byte in 1_u8..0x80) {
        let mut memory = Bytes::default();
        memory.put(NAME.saturating_mul(16), &[byte; 300]);
        let read = key_at(Guest::sole(&mut memory), (Encoding::Ansi, NAME.saturating_mul(16)), Hash::Number);
        prop_assert!(matches!(read, Err(Halt::Refused(_))));
    }
}

#[test]
fn locking_gives_the_pointer_and_freeing_does_nothing() {
    let mut state = state(Data { entry: 0, rva: 0, size: 0, language: 0 });
    assert_eq!(lock_resource(&mut state, (Hglobal(5),)), Ok(Answer::new(5)));
    assert_eq!(free_resource(&mut state, (Hglobal(5),)), Ok(Answer::new(0)));
}
