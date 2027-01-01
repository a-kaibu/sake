use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::faces::calls::tests::{Held, OUT, held, memory, read};
use crate::fonts::{Look, WESTERN};
use sake_winapi::portable::Portable as _;

impl Table for Held {
    fn interop(&self, ComObject(this): ComObject) -> Option<u32> {
        (this == 6).then_some(0x100)
    }
}

pub(in crate::interop) fn interop<'a>(table: &'a Held, memory: &'a mut BTreeMap<u32, u8>) -> Interop<'a> {
    let process = kome::ProcessId::saved(1, core::num::NonZeroU32::MIN, kome::InstanceId::new(1));
    Interop { table, guest: Guest::new(memory, process), machine: &WESTERN, files: &[] }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn a_font_is_written_as_a_logfont(at in any::<prop::sample::Index>(), this in 0_u32..8, font in 0_u32..8) {
        let table = held(at);
        let mut memory = memory();
        let system = OUT + 0x60;
        let args = (ComObject(this), ComObject(font), Va::new(OUT), Va::new(system));
        let asked = convert_font(interop(&table, &mut memory), args);
        if this != 6 || (font != 0 && font != 5) {
            prop_assert_eq!(asked, Err(Halt::Refused(DwriteCase::NotObject.into())));
            return Ok(());
        }
        let written = read(&memory, OUT, 92);
        if font == 0 {
            prop_assert_eq!(asked, Ok(Answer::new(E_INVALIDARG)));
            prop_assert_eq!(written, vec![0; 92]);
        } else if let Some(found) = logfont(&WESTERN, table.0) {
            prop_assert_eq!(asked, Ok(Answer::new(S_OK)));
            prop_assert_eq!(&written[16..20], &found.weight.to_le_bytes()[..]);
            prop_assert_eq!(written[20], found.italic);
            prop_assert_eq!(read(&memory, system, 4), 1_u32.to_le_bytes().to_vec());
        } else {
            prop_assert_eq!(asked, Err(Halt::Refused(DwriteCase::StrangeFace.into())));
        }
    }

    #[test]
    fn a_face_is_written_as_a_logfont(at in any::<prop::sample::Index>(), face in prop_oneof![Just(0_u32), Just(3), Just(5)]) {
        let table = held(at);
        let mut memory = memory();
        let asked = convert_face(interop(&table, &mut memory), (ComObject(6), ComObject(face), Va::new(OUT)));
        if face == 5 {
            prop_assert_eq!(asked, Err(Halt::Refused(DwriteCase::NotObject.into())));
        } else if face == 0 {
            prop_assert_eq!(asked, Ok(Answer::new(E_INVALIDARG)));
            prop_assert_eq!(read(&memory, OUT, 92), vec![0; 92]);
        } else if let Some(found) = logfont(&WESTERN, table.0) {
            prop_assert_eq!(asked, Ok(Answer::new(S_OK)));
            prop_assert_eq!(&read(&memory, OUT, 92)[16..20], &found.weight.to_le_bytes()[..]);
        }
    }

    #[test]
    fn an_unmatched_name_leaves_a_null_font(weight: i32, italic: u8) {
        let table = Held(Look { row: WESTERN.shapes[0].fonts[0], added: 0 });
        let mut memory: BTreeMap<u32, u8> = (OUT..OUT + 0x80).map(|at| (at, 0)).collect();
        memory.insert(OUT + 16, weight.to_le_bytes()[0]);
        memory.insert(OUT + 20, italic);
        memory.insert(OUT + 28, b'?');
        let out = WordOut::from_slot(u64::from(OUT + 0x70), sake_winapi::word::Word::Narrow).unwrap();
        let step = CreateFontFromLogfont::start(interop(&table, &mut memory), (ComObject(6), Va::new(OUT), out));
        prop_assert!(matches!(step, Ok(Step::Done(answer)) if answer == Answer::new(DWRITE_E_NOFONT)));
    }
}
