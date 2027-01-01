use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::names::{get_atom_name_w, global_get_atom_name_w};
use super::{Desk, Scope, add_atom_w, delete_atom, find_atom_w, global_add_atom_w, read_name};
use crate::atoms::{Atoms, FIRST_STRING_ATOM, Named};
use crate::codepage::CodePage;
use sake_winapi::encoding::Encoding;
use crate::testing::process;

/// 名前を置く番地と、名前を読み戻す番地。
const NAME: u32 = 0x0041_0000;
const OUT: u32 = 0x0042_0000;

/// 二つの表と、番地からバイトへのメモリ。
struct Bench {
    local: Atoms,
    global: Atoms,
    connected: bool,
    memory: BTreeMap<u32, u8>,
    process: kome::ProcessId,
}

impl Bench {
    fn new(name: &[u16], connected: bool) -> Self {
        let mut memory = BTreeMap::new();
        for (offset, byte) in (0u32..).zip(name.iter().copied().chain([0]).flat_map(u16::to_le_bytes)) {
            memory.insert(NAME.wrapping_add(offset), byte);
        }
        for offset in 0..600u32 {
            memory.insert(OUT.wrapping_add(offset), 0xAA);
        }
        Self { local: Atoms::default(), global: Atoms::default(), connected, memory, process: process().1 }
    }

    fn read(&self, len: u32) -> Vec<u16> {
        let bytes: Vec<u8> = (0..len.wrapping_mul(2)).filter_map(|offset| self.memory.get(&OUT.wrapping_add(offset)).copied()).collect();
        bytes.as_chunks::<2>().0.iter().copied().map(u16::from_le_bytes).collect()
    }
}

impl Desk for Bench {
    fn table(&mut self, scope: Scope) -> &mut Atoms {
        match scope {
            Scope::Local => &mut self.local,
            Scope::Global => &mut self.global,
        }
    }

    fn connected(&mut self) -> Result<bool, sake_winapi::step::Halt> {
        Ok(self.connected)
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }

    fn guest(&mut self) -> Guest<'_> {
        Guest::new(&mut self.memory, self.process)
    }
}

proptest! {
    /// 足した名前は、探すと同じ番号、番号から読むと同じ綴り。消すと無くなる。
    #[test]
    fn an_added_name_is_found_read_back_and_deleted(name in "[A-Za-z][A-Za-z0-9 ]{0,40}") {
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut bench = Bench::new(&units, true);
        let added = add_atom_w(&mut bench, (Va::new(NAME),));
        prop_assert_eq!(added, Ok(Answer::new(u32::from(FIRST_STRING_ATOM))));
        prop_assert_eq!(find_atom_w(&mut bench, (Va::new(NAME),)), added);
        let atom = Number(u32::from(FIRST_STRING_ATOM));
        let length = u32::try_from(units.len()).map_err(|_| TestCaseError::fail("長すぎる"))?;
        prop_assert_eq!(get_atom_name_w(&mut bench, (atom, Va::new(OUT), DataLength(100))), Ok(Answer::new(length)));
        prop_assert_eq!(bench.read(length), units);
        prop_assert_eq!(delete_atom(&mut bench, (atom,)), Ok(Answer::new(0)));
        prop_assert_eq!(find_atom_w(&mut bench, (Va::new(NAME),)), Ok(Answer::fail(WinError::FILE_NOT_FOUND, 0)));
    }

    /// user32 を読み込んでいないプロセスは、グローバルの表を使えない。
    #[test]
    fn the_global_table_needs_user32(name in "[A-Za-z]{1,20}") {
        let mut bench = Bench::new(&name.encode_utf16().collect::<Vec<u16>>(), false);
        let denied = Ok(Answer::fail(WinError::ACCESS_DENIED, 0));
        prop_assert_eq!(global_add_atom_w(&mut bench, (Va::new(NAME),)), denied);
        prop_assert_eq!(global_get_atom_name_w(&mut bench, (Number(u32::from(FIRST_STRING_ATOM)), Va::new(OUT), DataLength(8))), denied);
        prop_assert_eq!(bench.global, Atoms::default());
    }

    /// 64KB 未満の引数は MAKEINTATOM。
    #[test]
    fn names_and_numbers_are_read_from_the_argument(value in 0u32..0x1_0000) {
        let mut bench = Bench::new(&[], true);
        let expected = match u16::try_from(value) {
            Ok(0) => Named::Null,
            Ok(atom) if atom >= FIRST_STRING_ATOM => Named::Reserved,
            Ok(atom) => Named::Integer(atom),
            Err(_) => Named::Long,
        };
        prop_assert_eq!(read_name(bench.guest(), Va::new(value), (Encoding::Wide, CodePage::Western)), Ok(expected));
    }
}
