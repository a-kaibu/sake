//! 書式の呼び出しを偽のメモリで。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Flags, LocaleNumber};
use sake_winapi::guest::{Guest, Va};

use super::{Formatting, get_currency_format_a, get_currency_format_ex, get_currency_format_w, get_number_format_a, get_number_format_ex, get_number_format_w};
use crate::codepage::CodePage;

const VALUE: u32 = 0x1000;
const OUT: u32 = 0x1100;

fn memory(value: &[u8]) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (VALUE..0x1200).map(|at| (at, 0xCC)).collect();
    for (at, &byte) in (VALUE..).zip(value.iter().chain(&[0])) {
        memory.insert(at, byte);
    }
    memory
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).chain([0, 0]).collect()
}

fn state(memory: &mut BTreeMap<u32, u8>) -> Formatting<'_> {
    Formatting { code_page: CodePage::Western, guest: Guest::sole(memory) }
}

proptest! {
    #[test]
    fn a_number_reaches_the_buffer(value in 0_u32..1_000_000, size in 0_u32..40) {
        let text = value.to_string();
        let mut named = memory(&wide(&text));
        let ex = get_number_format_ex(state(&mut named), (Va::new(0), Flags(0), Va::new(VALUE), Va::new(0), Va::new(OUT), DataLength(size))).unwrap();
        let args = (LocaleNumber(0x409), Flags(0), Va::new(VALUE), Va::new(0), Va::new(OUT), DataLength(size));
        let mut numbered = memory(&wide(&text));
        let w = get_number_format_w(state(&mut numbered), args).unwrap();
        prop_assert_eq!(ex, w);
        let mut narrow = memory(text.as_bytes());
        prop_assert_eq!(get_number_format_a(state(&mut narrow), args).unwrap().value, w.value);
    }

    #[test]
    fn money_reaches_the_buffer(value in 0_u32..1_000_000, size in 0_u32..40) {
        let text = value.to_string();
        let mut named = memory(&wide(&text));
        let ex = get_currency_format_ex(state(&mut named), (Va::new(0), Flags(0), Va::new(VALUE), Va::new(0), Va::new(OUT), DataLength(size))).unwrap();
        let args = (LocaleNumber(0x409), Flags(0), Va::new(VALUE), Va::new(0), Va::new(OUT), DataLength(size));
        let mut numbered = memory(&wide(&text));
        let w = get_currency_format_w(state(&mut numbered), args).unwrap();
        prop_assert_eq!(ex, w);
        let mut narrow = memory(text.as_bytes());
        prop_assert_eq!(get_currency_format_a(state(&mut narrow), args).unwrap().value, w.value);
    }
}
