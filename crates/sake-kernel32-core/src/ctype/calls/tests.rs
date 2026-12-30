//! 文字の種類と写しの関数の性質。

use proptest::prelude::*;
use sake_winapi::args::{DataLength, Flags, LocaleNumber, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::LongPtr;
use sake_winapi::step::Answer;

use super::{Mapping, Typing, get_string_type_a, get_string_type_ex_w, get_string_type_w, lc_map_string_ex, lc_map_string_w, map_bytes};
use crate::codepage::CodePage;
use crate::testing::Bytes;

const TEXT: u32 = 0x1_0000;
const OUT: u32 = 0x2_0000;

struct Program(Bytes);

impl Typing for Program {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.0)
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }
}

fn program(text: &[u8]) -> Program {
    let mut memory = Bytes::default();
    memory.put(TEXT, text);
    memory.put(OUT, &[0xAA; 64]);
    Program(memory)
}

proptest! {
    #[test]
    fn wide_text_is_classified_and_mapped(letter in "[a-z]", locale in prop_oneof![Just(0x409_u32), Just(0x411)]) {
        let unit = u16::from(letter.as_bytes()[0]);
        let mut state = program(&[unit.to_le_bytes()[0], 0, 0, 0]);
        let args = (Number(1), Va::new(TEXT), DataLength(1), Va::new(OUT));
        prop_assert_eq!(get_string_type_w(&mut state, args), Ok(Answer::new(1)));
        prop_assert_eq!(get_string_type_ex_w(&mut state, (LocaleNumber(locale), Number(1), Va::new(TEXT), DataLength(1), Va::new(OUT))), Ok(Answer::new(1)));
        let upper = (LocaleNumber(locale), Flags(0x200), Va::new(TEXT), DataLength(1), Va::new(OUT), DataLength(8));
        prop_assert_eq!(lc_map_string_w(&mut state, upper), Ok(Answer::new(1)));
        prop_assert_eq!(state.guest().read::<1>(Va::new(OUT)), Ok([unit.to_le_bytes()[0].to_ascii_uppercase()]));
        let named = (Va::new(0), Flags(0x200), Va::new(TEXT), DataLength(1), Va::new(OUT), DataLength(8), Va::new(0), Va::new(0), LongPtr(0));
        prop_assert_eq!(lc_map_string_ex(&mut state, named), Ok(Answer::new(1)));
    }

    #[test]
    fn narrow_text_is_classified_and_mapped(letter in "[a-z]") {
        let mut state = program(letter.as_bytes());
        let kind = (LocaleNumber(0x409), Number(1), Va::new(TEXT), DataLength(1), Va::new(OUT));
        prop_assert_eq!(get_string_type_a(&mut state, kind), Ok(Answer::new(1)));
        let upper = Mapping { locale: 0x409, flags: 0x200, text: TEXT, len: 1, dest: OUT, room: 8 };
        prop_assert_eq!(map_bytes(&mut state, upper), Ok(Answer::new(1)));
        prop_assert_eq!(state.guest().read::<1>(Va::new(OUT)), Ok([letter.as_bytes()[0].to_ascii_uppercase()]));
        let refused = Mapping { locale: 0x409, flags: 0, text: TEXT, len: 1, dest: OUT, room: 8 };
        prop_assert_eq!(map_bytes(&mut state, refused), Ok(Answer::fail(WinError::INVALID_FLAGS, 0)));
    }
}
