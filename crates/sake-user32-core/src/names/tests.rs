//! 名前の引数の読み取りの性質。

use sake_winapi::args::Wide;
use proptest::prelude::*;
use sake_winapi::guest::Va;

use super::{class_name, name};
use crate::testing::{guest_of, memory_at};

const AT: u32 = 0x0001_0000;

proptest! {
    #[test]
    fn a_name_is_an_atom_or_a_string(atom in 0..0x1_0000_u32, text in "[A-Za-z]{0,7}") {
        let mut bytes = text.clone().into_bytes();
        bytes.resize(8, 0);
        let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|chunk| u32::from_le_bytes(*chunk)).collect();
        let mut memory = memory_at(AT, &words);
        let mut guest = guest_of(&mut memory);
        prop_assert_eq!(name(&mut guest, Va::new(atom)).unwrap(), Err(u16::try_from(atom).unwrap()));
        prop_assert_eq!(name(&mut guest, Va::new(AT)).unwrap(), Ok(text.into_bytes()));
    }

    #[test]
    fn a_wide_class_name_is_ascii(text in "[A-Za-z]{0,7}", other in 0x80..0x3000_u16) {
        for (units, plain) in [(text.encode_utf16().collect::<Vec<_>>(), true), (vec![other], false)] {
            let mut bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
            bytes.resize(16, 0);
            let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|chunk| u32::from_le_bytes(*chunk)).collect();
            let mut memory = memory_at(AT, &words);
            let found = class_name::<Wide>(&mut guest_of(&mut memory), Va::new(AT));
            prop_assert_eq!(found.ok(), plain.then(|| Ok(text.clone().into_bytes())));
        }
    }
}
