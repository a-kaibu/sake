use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::*;
use crate::fonts::{FontRow, WESTERN};

const NAME: u32 = 0x1000;
const OUT: u32 = 0x2000;

/// 集まり 1 と、書体 2 と、同じ書体の実体 3 を持つ表。
pub(crate) struct Held(pub(crate) Look);

impl Table for Held {
    fn collection(&self, ComObject(this): ComObject) -> Option<(Model, bool)> {
        (this == 1).then_some((Model::Shapes, false))
    }

    fn font(&self, ComObject(this): ComObject) -> Option<Look> {
        (this == 2).then_some(self.0)
    }

    fn face(&self, ComObject(this): ComObject) -> Option<Look> {
        (this == 3).then_some(self.0)
    }
}

fn memory() -> BTreeMap<u32, u8> {
    (NAME..NAME + 0x1100).map(|at| (at, 0xAA)).collect()
}

fn fonts<'a>(table: &'a Held, memory: &'a mut BTreeMap<u32, u8>) -> Fonts<'a> {
    let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    Fonts { subject: Subject::Font, table, guest: Guest::new(memory, process), machine: &WESTERN }
}

fn read<const N: usize>(memory: &mut BTreeMap<u32, u8>, at: u32) -> [u8; N] {
    Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))).read(Va::new(at)).unwrap()
}

pub(crate) fn every_font() -> Vec<&'static FontRow> {
    WESTERN.shapes.iter().flat_map(|family| family.fonts.iter().copied()).collect()
}

#[test]
fn a_font_answers_its_numbers() {
    let row = every_font()[0];
    let table = Held(Look { row, added: 0 });
    let mut memory = memory();
    let this = (ComObject(2),);
    let look = table.0;
    assert_eq!(get_weight(fonts(&table, &mut memory), this), Ok(Answer::new(look.look_number(Word::Weight))));
    assert_eq!(get_stretch(fonts(&table, &mut memory), this), Ok(Answer::new(look.look_number(Word::Stretch))));
    assert_eq!(get_style(fonts(&table, &mut memory), this), Ok(Answer::new(look.look_number(Word::Style))));
    assert_eq!(is_symbol_font(fonts(&table, &mut memory), this), Ok(Answer::new(row.symbol)));
    assert_eq!(get_simulations(fonts(&table, &mut memory), this), Ok(Answer::new(row.simulations)));
    assert!(get_weight(fonts(&table, &mut memory), (ComObject(1),)).is_err());
}

proptest! {
    #[test]
    fn a_face_answers_the_same_values_as_its_font(at in any::<prop::sample::Index>()) {
        let row = *at.get(&every_font());
        let table = Held(Look { row, added: 0 });
        let (mut font, mut face) = (memory(), memory());
        fn as_face<'a>(table: &'a Held, memory: &'a mut BTreeMap<u32, u8>) -> Fonts<'a> {
            Fonts { subject: Subject::Face, ..fonts(table, memory) }
        }
        prop_assert_eq!(get_simulations(fonts(&table, &mut font), (ComObject(2),)), get_simulations(as_face(&table, &mut face), (ComObject(3),)));
        prop_assert_eq!(is_symbol_font(fonts(&table, &mut font), (ComObject(2),)), is_symbol_font(as_face(&table, &mut face), (ComObject(3),)));
        prop_assert!(get_metrics(as_face(&table, &mut face), (ComObject(3), Va::new(OUT))).is_ok());
        prop_assert!(get_metrics(fonts(&table, &mut font), (ComObject(2), Va::new(OUT))).is_ok());
        prop_assert_eq!(read::<20>(&mut font, OUT), read::<20>(&mut face, OUT));
        prop_assert!(get_simulations(as_face(&table, &mut face), (ComObject(2),)).is_err());
    }

    #[test]
    fn a_font_writes_its_design_metrics(at in any::<prop::sample::Index>()) {
        let all = every_font();
        let row = *at.get(&all);
        let table = Held(Look { row, added: 0 });
        let mut memory = memory();
        prop_assert_eq!(get_metrics(fonts(&table, &mut memory), (ComObject(2), Va::new(OUT))), Ok(Answer::new(0)));
        let written: [u8; 20] = read(&mut memory, OUT);
        prop_assert!(written.chunks(2).zip(row.metrics).all(|(bytes, word)| bytes == word.to_le_bytes()));
    }

    #[test]
    fn a_collection_counts_its_families(this in 0_u32..4) {
        let table = Held(Look { row: every_font()[0], added: 0 });
        let mut memory = memory();
        let count = u32::try_from(rows(&WESTERN, Model::Shapes, false).len()).unwrap();
        let counted = get_font_family_count(fonts(&table, &mut memory), (ComObject(this),));
        let model = get_font_family_model(fonts(&table, &mut memory), (ComObject(this),));
        prop_assert_eq!(counted.is_ok(), this == 1);
        prop_assert!(counted.is_err() || counted == Ok(Answer::new(count)));
        prop_assert!(model.is_err() == (this != 1) && (model.is_err() || model == Ok(Answer::new(1))));
    }

    #[test]
    fn a_family_is_found_by_its_name(at in any::<prop::sample::Index>(), shout: bool) {
        let table = Held(Look { row: every_font()[0], added: 0 });
        let mut memory = memory();
        let families = rows(&WESTERN, Model::Shapes, false);
        let index = at.index(families.len());
        let (_, name) = families[index].names[0];
        let name = if shout { name.to_ascii_uppercase() } else { name.to_owned() };
        let bytes: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        Guest::new(&mut memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))).write(Va::new(NAME), &bytes).unwrap();
        let asked = (ComObject(1), Va::new(NAME), Va::new(OUT), Va::new(OUT + 4));
        prop_assert_eq!(find_family_name(fonts(&table, &mut memory), asked), Ok(Answer::new(0)));
        let found = usize::try_from(u32::from_le_bytes(read(&mut memory, OUT))).unwrap();
        prop_assert_eq!(u32::from_le_bytes(read(&mut memory, OUT + 4)), 1);
        prop_assert!(families[found].names.iter().any(|(_, other)| other.eq_ignore_ascii_case(&name)));
    }
}
