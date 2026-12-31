use proptest::prelude::*;
use sake_variant::locale::Locale;
use sake_winapi::args::{Flags, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::portable::VariantAt;
use sake_winapi::step::Operation;
use sake_winapi::word::Word;

use super::VariantChangeType;
use crate::errand::Calling;
use crate::fixture::Fake;

/// VARIANT の置き場所。
const AT: Va = Va::new(0x100);
/// VT_I4。
const LONG: u32 = 3;
/// VT_BSTR。
const TEXT: u32 = 8;

fn calling(machine: &mut Fake) -> Calling<'_> {
    Calling { machine, default: Locale::English, word: Word::Narrow }
}

proptest! {
    #[test]
    fn a_number_comes_back_from_its_spelling(number: i32) {
        let mut machine = Fake::new();
        let words = [LONG, 0, number.cast_unsigned(), 0];
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        machine.guest().write(AT, &bytes).unwrap();
        VariantChangeType::start(calling(&mut machine), (VariantAt::narrow(AT), VariantAt::narrow(AT), Flags(0), ValueType(TEXT))).unwrap();
        VariantChangeType::start(calling(&mut machine), (VariantAt::narrow(AT), VariantAt::narrow(AT), Flags(0), ValueType(LONG))).unwrap();
        prop_assert_eq!(machine.read(AT.wrapping_add(8), 4), number.to_le_bytes().to_vec());
        prop_assert!(machine.blocks.is_empty());
    }
}
