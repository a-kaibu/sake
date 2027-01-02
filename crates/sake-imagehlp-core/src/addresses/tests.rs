use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::files::names::{NameKind, NamePage};
use sake_winapi::alloc::{Blocks, SoleHeap};
use sake_winapi::args::Flags;

use super::*;
use crate::search::sym_initialize;
use crate::symbols::Sessions;

/// 像の大きさ。
pub(crate) const SIZE: u32 = 0x1000;

/// export と `.pdata` を持つ x64 の像を一つ置いたプロセス。
pub(crate) struct Fake {
    sessions: Sessions,
    pub(crate) heap: SoleHeap,
    pub(crate) base: u32,
}

impl Fake {
    /// `exports` は名前の表の順の位置、`functions` は重ならない関数の始まりと長さ。
    pub(crate) fn new(exports: &[u32], functions: &[(u32, u32)], coff: u32) -> Self {
        let mut heap = SoleHeap::new();
        let base = heap.take(SIZE, true).unwrap().unwrap();
        let count = u32::try_from(exports.len()).unwrap();
        let mut put = |at: u32, words: &[u32]| heap.guest().write_words(Va::new(base.wrapping_add(at)), words).unwrap();
        put(0x3C, &[0x40]);
        put(0x50, &[coff]);
        put(0x58, &[0x20B]);
        put(0x90, &[SIZE]);
        put(0xC4, &[16]);
        put(0xC8, &[0x200, 40]);
        put(0xE0, &[0x400, u32::try_from(functions.len()).unwrap().wrapping_mul(12)]);
        // 関数の番地、名前、序数の表。
        put(0x214, &[count, count, 0x240, 0x280, 0x2C0]);
        for (at, &rva) in (0_u32..).zip(exports) {
            let name = 0x500_u32.wrapping_add(at.wrapping_mul(8));
            put(0x240_u32.wrapping_add(at.wrapping_mul(4)), &[rva]);
            put(0x280_u32.wrapping_add(at.wrapping_mul(4)), &[name]);
            put(0x2C0_u32.wrapping_add(at.wrapping_mul(2)), &[at]);
            put(name, &[u32::from_le_bytes([b'n', b'0'.wrapping_add(u8::try_from(at).unwrap()), 0, 0])]);
        }
        for (at, &(begin, length)) in (0_u32..).zip(functions) {
            put(0x400_u32.wrapping_add(at.wrapping_mul(12)), &[begin, begin.wrapping_add(length), begin]);
        }
        Self { sessions: Sessions::default(), heap, base }
    }
}

impl Debugging for &mut Fake {
    fn sessions(&mut self) -> &mut Sessions {
        &mut self.sessions
    }

    fn base_at(&mut self, at: u32) -> Option<u32> {
        (self.base..self.base.wrapping_add(SIZE)).contains(&at).then_some(self.base)
    }

    fn memory(&mut self) -> &mut dyn Blocks {
        &mut self.heap
    }

    fn word(&mut self) -> Word {
        Word::Wide
    }

    fn symbol_file(&mut self, _base: u32, _pdb: &[u8], _search: &[u8]) -> Result<bool, Halt> {
        Ok(false)
    }

    fn names(&mut self) -> NamePage {
        NamePage { region: CodePage::Western, kind: NameKind::default() }
    }

    fn environment(&mut self, _name: &[u8]) -> Result<Option<Vec<u8>>, Halt> {
        Ok(None)
    }

    fn module_path(&mut self, base: u32) -> Option<Vec<u8>> {
        (base == self.base).then(|| b"C:\\game\\game.exe".to_vec())
    }

    fn file_exists(&mut self, _path: &[u8]) -> Result<bool, Halt> {
        Ok(false)
    }
}

pub(crate) const ME: Handle = Handle(0xFFFF_FFFF);

proptest! {
    /// 番地のシンボルは、位置ごとに名前の順で先の一つを残した一覧を後ろから探すのと同じ。
    #[test]
    fn the_symbol_is_the_last_export_before_the_address(rvas in prop::collection::vec(0..64_u32, 0..12), at in 0..70_u32) {
        let exports: Vec<Export> = (1_u32..).zip(&rvas).map(|(index, &rva)| Export { rva, index, name: 0 }).collect();
        let expected = (0..=at).rev().find_map(|rva| {
            let export = *exports.iter().find(|export| export.rva == rva)?;
            let size = (rva.wrapping_add(1)..64).find(|&next| rvas.contains(&next)).map_or(0, |next| next.wrapping_sub(rva));
            Some(Nearest { export, size })
        });
        prop_assert_eq!(nearest(&exports, at), expected);
    }

    /// SymFromAddr、SymGetSymFromAddr64、SymGetLineFromAddr64、SymFunctionTableAccess64 の答えは、像を作った値を順に調べた答えと同じ。
    #[test]
    fn the_queries_answer_from_the_image(
        exports in prop::collection::vec(0x600..0xF00_u32, 1..8),
        gaps in prop::collection::vec((1..32_u32, 1..32_u32), 0..6),
        at in 0x500..0x1000_u32,
    ) {
        let mut end = 0x600;
        let functions: Vec<(u32, u32)> = gaps.iter().map(|&(gap, length)| {
            let begin = u32::wrapping_add(end, gap);
            end = begin.wrapping_add(length);
            (begin, length)
        }).collect();
        let mut state = Fake::new(&exports, &functions, 0);
        let address = LargeInteger(u64::from(state.base.wrapping_add(at)));
        sym_initialize(&mut state, (ME, Va::new(0), Flags(1))).unwrap();
        let line = sym_get_line_from_addr(&mut state, (ME, address, Va::new(0), Va::new(0))).unwrap();
        prop_assert_eq!((line.value, line.error), (0, Some(WinError::INVALID_ADDRESS)));

        let symbol = state.heap.take(120, true).unwrap().unwrap();
        state.heap.guest().write_words(Va::new(symbol), &[SYMBOL_SIZE]).unwrap();
        state.heap.guest().write_words(Va::new(symbol.wrapping_add(80)), &[16]).unwrap();
        let answer = sym_from_addr(&mut state, (ME, address, Va::new(0), Va::new(symbol))).unwrap();
        let found = exports.iter().copied().filter(|&rva| rva <= at).max();
        prop_assert_eq!(answer.value, u32::from(found.is_some()));
        if let Some(rva) = found {
            let [low] = state.heap.guest().words(Va::new(symbol.wrapping_add(56))).unwrap();
            prop_assert_eq!(low, state.base.wrapping_add(rva));
        }

        // SymGetSymFromAddr64 は同じシンボルを IMAGEHLP_SYMBOL64 に書く。
        let other = state.heap.take(64, true).unwrap().unwrap();
        state.heap.guest().write_words(Va::new(other.wrapping_add(24)), &[16]).unwrap();
        let answer = sym_get_sym_from_addr64(&mut state, (ME, address, Va::new(0), Va::new(other))).unwrap();
        prop_assert_eq!(answer.value, u32::from(found.is_some()));
        if let Some(rva) = found {
            let [low] = state.heap.guest().words(Va::new(other.wrapping_add(8))).unwrap();
            prop_assert_eq!(low, state.base.wrapping_add(rva));
        }

        let record = sym_function_table_access(&mut state, (ME, address)).unwrap();
        if let Some(&(begin, length)) = functions.iter().find(|&&(begin, length)| (begin..begin.wrapping_add(length)).contains(&at)) {
            let words = state.heap.guest().words::<3>(Va::new(record.value)).unwrap();
            prop_assert_eq!(words, [begin, begin.wrapping_add(length), begin]);
        } else {
            prop_assert_eq!(record.value, 0);
        }
    }

    /// COFF のシンボルを持つ像は、数がいくつでも断る。
    #[test]
    fn images_with_coff_symbols_are_refused(coff in 0..4_u32) {
        let mut state = Fake::new(&[0x600], &[], coff);
        let base = state.base;
        let image = Loaded::at(&mut state.heap.guest(), base).unwrap();
        prop_assert_eq!(image.coff_symbols(&mut state.heap.guest()).unwrap(), coff);
        sym_initialize(&mut state, (ME, Va::new(0), Flags(1))).unwrap();
        let asked = sym_get_line_from_addr(&mut state, (ME, LargeInteger(u64::from(base)), Va::new(0), Va::new(0)));
        prop_assert_eq!(asked.is_err(), coff != 0);
    }
}
