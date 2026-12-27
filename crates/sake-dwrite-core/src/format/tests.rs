use proptest::prelude::*;
use sake_winapi::args::{ComObject, EnumNumber, SingleBits};
use sake_winapi::step::Answer;

use super::{Design, Format, Formats, Table, get_font_size, get_incremental_tab_stop, get_text_alignment, set_incremental_tab_stop, set_text_alignment};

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
    One(Format::new(0, Vec::new(), Vec::new(), Design { weight: 400, style: 0, stretch: 5, size: 12.0_f32.to_bits() }))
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
