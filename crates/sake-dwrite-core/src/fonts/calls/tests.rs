use proptest::prelude::*;
use sake_winapi::args::{ComObject, EnumNumber, Number};
use sake_winapi::guest::Va;
use sake_winapi::portable::{Portable as _, WordOut};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::Word;

use super::*;
use crate::coverage::measured;
use crate::faces::calls::tests::{OUT, glyphs, held, memory, read};

fn out() -> WordOut {
    WordOut::from_slot(u64::from(OUT), Word::Narrow).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_missing_file_answers_only_what_was_measured(at in any::<prop::sample::Index>(), point: u32, this in 0_u32..7) {
        let table = held(at);
        let mut memory = memory();
        let asked = has_character(glyphs(&table, &[], &mut memory), (ComObject(this), Number(point), Va::new(OUT)));
        let known = if this == 5 { measured(table.0, point) } else { None };
        match known {
            Some(has) => {
                prop_assert_eq!(asked, Ok(Answer::new(0)));
                prop_assert_eq!(read(&memory, OUT, 4), u32::from(has).to_le_bytes().to_vec());
            }
            None => {
                let refused = if this == 5 { DwriteCase::AbsentFontFile } else { DwriteCase::NotObject };
                prop_assert_eq!(asked, Err(Halt::Refused(refused.into())));
                prop_assert_eq!(read(&memory, OUT, 4), vec![if this == 5 { 0 } else { 0xAA }; 4]);
            }
        }
    }

    #[test]
    fn an_unknown_id_gives_no_strings(at in any::<prop::sample::Index>(), id in 22_u32..) {
        let table = held(at);
        let mut memory = memory();
        let args = (ComObject(5), EnumNumber(id), out(), Va::new(OUT + 4));
        let step = GetInformationalStrings::start(glyphs(&table, &[], &mut memory), args);
        prop_assert!(matches!(step, Ok(Step::Done(answer)) if answer == Answer::new(0)));
        prop_assert_eq!(read(&memory, OUT, 8), vec![0; 8]);
        let done = GetInformationalStrings::resume(glyphs(&table, &[], &mut memory), out(), id);
        prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer == Answer::new(0)));
        prop_assert_eq!(read(&memory, OUT, 4), id.to_le_bytes().to_vec());
    }
}
