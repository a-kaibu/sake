use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;
use sake_winapi::step::Answer;

use sake_winapi::args::{ComObject, Param};

use super::*;
use crate::collections::Subject;
use crate::collections::tests::{Held, every_font};
use crate::fonts::{Look, WESTERN};

const OUT: u32 = 0x2000;

fn memory() -> BTreeMap<u32, u8> {
    (OUT..OUT + 0x40).map(|at| (at, 0xAA)).collect()
}

fn process() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

fn fonts<'a>(table: &'a Held, memory: &'a mut BTreeMap<u32, u8>) -> Fonts<'a> {
    Fonts { subject: Subject::Face, table, guest: Guest::new(memory, process()), machine: &WESTERN }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_face_answers_its_numbers(at in any::<prop::sample::Index>(), this in 0_u32..5) {
        let row = *at.get(&every_font());
        let table = Held(Look { row, added: 0 });
        let mut memory = memory();
        let look = table.0;
        let answers = [
            (get_type(fonts(&table, &mut memory), (ComObject(this),)), Word::Kind),
            (get_index(fonts(&table, &mut memory), (ComObject(this),)), Word::Index),
            (get_glyph_count(fonts(&table, &mut memory), (ComObject(this),)), Word::Glyphs),
        ];
        for (answer, word) in answers {
            prop_assert_eq!(answer.is_ok(), this == 3);
            prop_assert!(answer.is_err() || answer == Ok(Answer::new(look.look_number(word))));
        }
        let released = release_font_table(fonts(&table, &mut memory), (ComObject(this), Param(0)));
        prop_assert_eq!(released.is_ok(), this == 3);
    }
}
