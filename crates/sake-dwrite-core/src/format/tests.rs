use proptest::prelude::*;
use sake_winapi::args::{ComObject, EnumNumber, SingleBits};
use sake_winapi::step::Answer;

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use sake_ordered::BTreeMap;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};

mod references;

use super::{Design, Format, Formats, Memory, Table, get_font_axis_value_count, get_font_family_name, get_font_family_name_length, get_font_size, get_incremental_tab_stop, get_line_spacing, get_line_spacing_2, get_locale_name, get_locale_name_length, get_text_alignment, set_font_fallback, set_incremental_tab_stop, set_line_spacing, set_line_spacing_2, set_text_alignment};

/// 形式を一つ持つ表。
struct One(Format);

impl Table for One {
    fn format(&self, ComObject(this): ComObject) -> Option<&Format> {
        (this == 1).then_some(&self.0)
    }

    fn format_mut(&mut self, ComObject(this): ComObject) -> Option<&mut Format> {
        (this == 1).then_some(&mut self.0)
    }
}

fn one() -> One {
    One(Format::new(0, vec![65, 66], vec![101], Design { weight: 400, style: 0, stretch: 5, size: 12.0_f32.to_bits() }))
}

#[test]
fn a_choice_is_set_and_read_back() {
    let mut table = one();
    assert_eq!(set_text_alignment(Formats(&mut table), (ComObject(1), EnumNumber(2))), Ok(Answer::new(0)));
    assert_eq!(set_text_alignment(Formats(&mut table), (ComObject(1), EnumNumber(4))), Ok(Answer::new(0x8007_0057)));
    assert_eq!(get_text_alignment(Formats(&mut table), (ComObject(1),)), Ok(Answer::new(2)));
    assert!(get_text_alignment(Formats(&mut table), (ComObject(2),)).is_err());
}

#[test]
fn the_getters_answer_from_the_table() {
    let mut table = one();
    assert_eq!(get_font_size(Formats(&mut table), (ComObject(1),)), Ok(Answer::single(12.0_f32.to_bits())));
    assert_eq!(set_incremental_tab_stop(Formats(&mut table), (ComObject(1), SingleBits(0))), Ok(Answer::new(0x8007_0057)));
    assert_eq!(get_incremental_tab_stop(Formats(&mut table), (ComObject(1),)), Ok(Answer::single(48.0_f32.to_bits())));
}

proptest! {
    #[test]
    fn a_tab_stop_is_kept_only_when_positive(bits: u32) {
        let mut table = one();
        let accepted = f32::from_bits(bits) > 0.0;
        let answered = set_incremental_tab_stop(Formats(&mut table), (ComObject(1), SingleBits(bits)));
        prop_assert_eq!(answered, Ok(Answer::new(if accepted { 0 } else { 0x8007_0057 })));
        prop_assert_eq!(table.0.tab, if accepted { bits } else { 48.0_f32.to_bits() });
    }
}

const IN: u32 = 0x1000;
const OUT: u32 = 0x1100;

fn process() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

fn bytes() -> BTreeMap<u32, u8> {
    (IN..IN + 0x200).map(|at| (at, 0)).collect()
}

fn memory<'a>(table: &'a mut One, bytes: &'a mut BTreeMap<u32, u8>) -> Memory<'a> {
    Memory { table, guest: Guest::new(bytes, process()) }
}

fn word(bytes: &mut BTreeMap<u32, u8>, at: u32) -> u32 {
    u32::from_le_bytes(Guest::new(bytes, process()).read(Va::new(at)).unwrap())
}

proptest! {
    #[test]
    fn names_are_counted_and_copied(size in 3_u32..8) {
        let (mut table, mut bytes) = (one(), bytes());
        prop_assert_eq!(get_font_family_name_length(Formats(&mut table), (ComObject(1),)), Ok(Answer::new(2)));
        prop_assert_eq!(get_locale_name_length(Formats(&mut table), (ComObject(1),)), Ok(Answer::new(1)));
        prop_assert_eq!(get_font_family_name(memory(&mut table, &mut bytes), (ComObject(1), Va::new(OUT), DataLength(size))), Ok(Answer::new(0)));
        prop_assert_eq!(word(&mut bytes, OUT), 0x0042_0041);
        prop_assert_eq!(get_locale_name(memory(&mut table, &mut bytes), (ComObject(1), Va::new(OUT), DataLength(size))), Ok(Answer::new(0)));
        prop_assert_eq!(word(&mut bytes, OUT), 0x0000_0065);
        prop_assert!(get_locale_name(memory(&mut table, &mut bytes), (ComObject(1), Va::new(0), DataLength(size))).is_err());
    }

    #[test]
    fn a_line_spacing_is_kept_only_when_accepted(method in 0_u32..5, height: u32, baseline: u32) {
        let (mut table, mut bytes) = (one(), bytes());
        let accepted = method <= 2 && f32::from_bits(height) >= 0.0 && !f32::from_bits(baseline).is_nan();
        let answer = Answer::new(if accepted { 0 } else { 0x8007_0057 });
        prop_assert_eq!(set_line_spacing(Formats(&mut table), (ComObject(1), EnumNumber(method), SingleBits(height), SingleBits(baseline))), Ok(answer));
        prop_assert_eq!(get_line_spacing(memory(&mut table, &mut bytes), (ComObject(1), Va::new(OUT), Va::new(OUT + 4), Va::new(OUT + 8))), Ok(Answer::new(0)));
        let kept = if accepted { (method, height, baseline) } else { (0, 0, 0) };
        prop_assert_eq!((word(&mut bytes, OUT), word(&mut bytes, OUT + 4), word(&mut bytes, OUT + 8)), kept);
        let given: Vec<u8> = [method, height, baseline, 0, 0].iter().flat_map(|word| word.to_le_bytes()).collect();
        Guest::new(&mut bytes, process()).write(Va::new(IN), &given).unwrap();
        prop_assert_eq!(set_line_spacing_2(memory(&mut table, &mut bytes), (ComObject(1), Va::new(IN))), Ok(answer));
        prop_assert_eq!(set_line_spacing_2(memory(&mut table, &mut bytes), (ComObject(1), Va::new(0))), Ok(Answer::new(0x8007_0057)));
        prop_assert_eq!(get_line_spacing_2(memory(&mut table, &mut bytes), (ComObject(1), Va::new(OUT))), Ok(Answer::new(0)));
        prop_assert_eq!(word(&mut bytes, OUT + 4), kept.1);
    }

    #[test]
    fn only_the_machine_fallback_is_set(fallback: u32) {
        let mut table = one();
        let answered = set_font_fallback(Formats(&mut table), (ComObject(1), ComObject(fallback)));
        prop_assert_eq!(answered.is_ok(), fallback == 0);
        prop_assert_eq!(get_font_axis_value_count(Formats(&mut table), (ComObject(1),)), Ok(Answer::new(0)));
    }
}
