use super::*;
use crate::testing::{Bytes, process};
use kome::ProcessId;
use proptest::prelude::*;
use sake_ordered::BTreeSet;

/// 入れ物の番地。
const OUT: u32 = 0x3_0000;
/// 確保したブロックの番地。
const BLOCK: u32 = 0x4_0000;
/// 書式の番地。
const SOURCE: u32 = 0x1_0000;
/// 値の配列の番地と、値の文字列の番地。
const VALUES: u32 = 0x2_0000;
const TEXT: u32 = 0x5_0000;

struct World {
    memory: Bytes,
    process: ProcessId,
    missing: BTreeSet<u32>,
    full: bool,
}

impl World {
    fn new() -> Self {
        Self { memory: Bytes::default(), process: process().1, missing: BTreeSet::new(), full: false }
    }

    fn units(&mut self, at: u32) -> Vec<u16> {
        Guest::new(&mut self.memory, self.process).wide_string(Va::new(at), 0x1000).unwrap().unwrap()
    }

    fn put_units(&mut self, at: u32, text: &str) {
        let bytes: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        self.memory.put(at, &bytes);
    }
}

impl Formatting for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::new(&mut self.memory, self.process)
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }

    fn thread_lcid(&self) -> Option<u32> {
        None
    }

    fn first_missing(&mut self, language: u32) -> bool {
        self.missing.insert(language)
    }

    fn alloc(&mut self, _: u32) -> Result<Option<u32>, Halt> {
        Ok((!self.full).then_some(BLOCK))
    }

    fn narrow(&self, units: &[u16]) -> Option<Vec<u8>> {
        units.iter().map(|unit| u8::try_from(*unit).ok()).collect()
    }
}

/// FORMAT_MESSAGE_FROM_SYSTEM と FORMAT_MESSAGE_ALLOCATE_BUFFER、FROM_STRING と ARGUMENT_ARRAY。
const FROM_SYSTEM: u32 = 0x1000;
const ALLOCATE: u32 = 0x100;
const FROM_STRING: u32 = 0x400;
const ARRAY: u32 = 0x2000;

fn narrow_args(flags: u32, id: u32, size: u32) -> NarrowArgs {
    (Flags(flags), Va::new(0), Number(id), Number(0), Va::new(OUT), DataLength(size), Va::new(0))
}

fn wide_args(flags: u32, id: u32, size: u32) -> WideArgs {
    (Flags(flags), Va::new(SOURCE), Number(id), Number(0), WordOut::narrow(Va::new(OUT)), DataLength(size), WordOut::narrow(Va::new(VALUES)))
}

proptest! {
    /// 収まれば文と 0 を書いて長さ、収まらなければ ERROR_INSUFFICIENT_BUFFER。確保すれば同じ長さの文をブロックに置く。
    #[test]
    fn a_system_message_fits_or_is_refused(size in 0_u32..200) {
        let mut world = World::new();
        let whole = format_message_a(&mut world, narrow_args(FROM_SYSTEM, 2, 1000)).unwrap();
        prop_assert!(whole.value > 1 && whole.error.is_none());
        let answer = format_message_a(&mut world, narrow_args(FROM_SYSTEM, 2, size)).unwrap();
        if size > whole.value {
            prop_assert_eq!(answer.value, whole.value);
        } else {
            prop_assert_eq!((answer.value, answer.error), (0, Some(WinError::INSUFFICIENT_BUFFER)));
        }
        let made = format_message_a(&mut world, narrow_args(FROM_SYSTEM | ALLOCATE, 2, size)).unwrap();
        prop_assert_eq!(made.value, whole.value);
        prop_assert_eq!(world.memory.byte(OUT.saturating_add(2)), Some(4));
        prop_assert_eq!(world.memory.byte(BLOCK.saturating_add(made.value)), Some(0));
        world.full = true;
        let full = format_message_a(&mut world, narrow_args(FROM_SYSTEM | ALLOCATE, 2, size)).unwrap();
        prop_assert_eq!(full.error, Some(WinError::NOT_ENOUGH_MEMORY));
    }

    /// 無い番号は ERROR_MR_MID_NOT_FOUND。
    #[test]
    fn a_missing_number_is_not_found(size in 0_u32..100) {
        let mut world = World::new();
        let answer = format_message_w(&mut world, wide_args(FROM_SYSTEM, 0x1_2345, size));
        prop_assert!(answer.is_err() || answer.is_ok_and(|answer| answer.error == Some(WinError::MR_MID_NOT_FOUND)));
    }

    /// 文字列の差し込みは値の配列の指す文字列を置く。
    #[test]
    fn inserts_take_the_array_values(word in "[a-z]{0,20}") {
        let mut world = World::new();
        world.put_units(SOURCE, "<%1>");
        world.put_units(TEXT, &word);
        world.memory.put(VALUES, &TEXT.to_le_bytes());
        let answer = format_message_w(&mut world, wide_args(FROM_STRING | ARRAY, 0, 100)).unwrap();
        let expected: Vec<u16> = format!("<{word}>").encode_utf16().collect();
        prop_assert_eq!(usize::try_from(answer.value).ok(), Some(expected.len()));
        prop_assert_eq!(world.units(OUT), expected);
    }
}
