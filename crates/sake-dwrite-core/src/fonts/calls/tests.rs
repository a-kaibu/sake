use proptest::prelude::*;
use sake_winapi::args::{ComObject, EnumNumber, Number};
use sake_winapi::guest::Va;
use sake_winapi::portable::{Portable as _, WordOut};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::Word;

use super::*;
use crate::faces::calls::tests::{OUT, glyphs, held, memory, read};

fn out() -> WordOut {
    WordOut::from_slot(u64::from(OUT), Word::Narrow).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_missing_file_is_refused(at in any::<prop::sample::Index>(), point: u32, this in 0_u32..7) {
        let table = held(at);
        let mut memory = memory();
        let asked = has_character(glyphs(&table, &[], &mut memory), (ComObject(this), Number(point), Va::new(OUT)));
        let refused = if this == 5 { DwriteCase::AbsentFontFile } else { DwriteCase::NotObject };
        prop_assert_eq!(asked, Err(Halt::Refused(refused.into())));
        prop_assert_eq!(read(&memory, OUT, 4), vec![if this == 5 { 0 } else { 0xAA }; 4]);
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

/// 機械に一部の書体だけがあると、太さや傾きを頼むレイアウトが拒まれる。
#[test]
fn every_real_font_of_segoe_ui_and_verdana_is_placed_on_the_machine() {
    let families = crate::fonts::WESTERN.shapes.iter().filter(|family| family.names.iter().any(|(_, name)| *name == "Segoe UI" || *name == "Verdana"));
    for font in families.flat_map(|family| family.real) {
        let file = font.path.rsplit('\\').next().unwrap().to_ascii_lowercase();
        assert!(sake_testkit::machine_font(&file).is_ok(), "{file}");
    }
}
