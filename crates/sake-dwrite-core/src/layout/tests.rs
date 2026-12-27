use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength, Index, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::calls::*;
use super::measured::{Item, Measured, conditioned};
use super::state::Layout;
use crate::strings::tests::word;
use crate::format::{Design, Format};

const OUT: u32 = 0x2000;
const RANGE: u32 = 0x2100;

/// 範囲の一つの値を読む方法。
type Get = fn(Layouts<'_>, (ComObject, Index, Va, Va)) -> Result<Answer, Halt>;

/// レイアウト 1 を持つ表。
pub(crate) struct One(pub(crate) Layout);

impl Table for One {
    fn layout(&self, ComObject(this): ComObject) -> Option<&Layout> {
        (this == 1).then_some(&self.0)
    }

    fn layout_mut(&mut self, ComObject(this): ComObject) -> Option<&mut Layout> {
        (this == 1).then_some(&mut self.0)
    }

    fn holds_collection(&self, ComObject(this): ComObject) -> bool {
        this == 5
    }
}

pub(crate) fn one(length: usize) -> One {
    let format = Format::new(0, vec![65, 66], vec![101], Design { weight: 400, style: 0, stretch: 5, size: 12.0_f32.to_bits() });
    One(Layout::new((9, format), vec![65; length], [1.0_f32.to_bits(), 2.0_f32.to_bits()], None).unwrap())
}

pub(crate) fn memory() -> BTreeMap<u32, u8> {
    (OUT..OUT + 0x200).map(|at| (at, 0xAA)).collect()
}

fn process() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

pub(crate) fn layouts<'a>(table: &'a mut One, memory: &'a mut BTreeMap<u32, u8>) -> Layouts<'a> {
    Layouts { table, guest: Guest::new(memory, process()) }
}

proptest! {
    #[test]
    fn the_range_of_a_style_is_read(position in 0_u32..100, length in 0_usize..50) {
        let mut table = one(length);
        let mut memory = memory();
        let asked = (ComObject(1), Index(position), Va::new(OUT), Va::new(RANGE));
        let expected: [(Get, u32); 6] = [
            (get_range_font_weight, 400),
            (get_range_font_style, 0),
            (get_range_font_stretch, 5),
            (get_range_font_size, 12.0_f32.to_bits()),
            (get_range_underline, 0),
            (get_range_strikethrough, 0),
        ];
        for (get, value) in expected {
            prop_assert_eq!(get(layouts(&mut table, &mut memory), asked), Ok(Answer::new(0)));
            prop_assert_eq!(word(&mut memory, OUT), value);
            prop_assert_eq!(word(&mut memory, RANGE), 0);
        }
        let spaced = (ComObject(1), Index(position), Va::new(OUT), Va::new(OUT + 4), Va::new(OUT + 8), Va::new(0));
        prop_assert_eq!(get_character_spacing(layouts(&mut table, &mut memory), spaced), Ok(Answer::new(0)));
        prop_assert_eq!(word(&mut memory, OUT + 8), 0);
        prop_assert!(get_range_font_weight(layouts(&mut table, &mut memory), (ComObject(2), Index(0), Va::new(OUT), Va::new(0))).is_err());
    }

    #[test]
    fn names_of_a_range_are_read(size in 0_u32..5) {
        let mut table = one(3);
        let mut memory = memory();
        let length = (ComObject(1), Index(0), Va::new(OUT), Va::new(RANGE));
        prop_assert_eq!(get_range_font_family_name_length(layouts(&mut table, &mut memory), length), Ok(Answer::new(0)));
        prop_assert_eq!(word(&mut memory, OUT), 2);
        prop_assert_eq!(get_range_locale_name_length(layouts(&mut table, &mut memory), length), Ok(Answer::new(0)));
        prop_assert_eq!(word(&mut memory, OUT), 1);
        let named = (ComObject(1), Index(0), Va::new(OUT), DataLength(size), Va::new(RANGE));
        let family = get_range_font_family_name(layouts(&mut table, &mut memory), named).unwrap();
        prop_assert_eq!(family.value == 0, size > 2);
        let locale = get_range_locale_name(layouts(&mut table, &mut memory), named).unwrap();
        prop_assert_eq!(locale.value == 0, size > 1);
        let null = (ComObject(1), Index(0), Va::new(0), DataLength(size), Va::new(RANGE));
        prop_assert!(get_range_locale_name(layouts(&mut table, &mut memory), null).is_err());
    }

    #[test]
    fn a_size_is_kept_only_when_accepted(bits: u32) {
        let mut table = one(3);
        let mut memory = memory();
        let accepted = f32::from_bits(bits) >= 0.0;
        let expected = Ok(Answer::new(if accepted { 0 } else { 0x8007_0057 }));
        prop_assert_eq!(set_max_width(layouts(&mut table, &mut memory), (ComObject(1), SingleBits(bits))), expected);
        prop_assert_eq!(set_max_height(layouts(&mut table, &mut memory), (ComObject(1), SingleBits(bits))), expected);
        let (width, height) = if accepted { (bits, bits) } else { (1.0_f32.to_bits(), 2.0_f32.to_bits()) };
        prop_assert_eq!(get_max_width(layouts(&mut table, &mut memory), (ComObject(1),)), Ok(Answer::single(width)));
        prop_assert_eq!(get_max_height(layouts(&mut table, &mut memory), (ComObject(1),)), Ok(Answer::single(height)));
    }

    #[test]
    fn an_item_is_found_by_its_object(objects in prop::collection::vec(0_u32..8, 0..6), wanted in 0_u32..8) {
        let items: Vec<Item> = objects.iter().map(|object| Item { object: *object, ..Item::default() }).collect();
        let measured = Measured { items, sign: None };
        let found = measured.item(wanted).map(|item| item.object);
        prop_assert_eq!(found, objects.contains(&wanted).then_some(wanted));
    }

    #[test]
    fn a_condition_overrides_the_wrapping_of_the_text(wraps: bool, condition in 0_u32..5) {
        let (after, forced) = conditioned(wraps, condition);
        prop_assert_eq!(forced, condition == 3);
        prop_assert_eq!(after, condition == 3 || (condition != 2 && wraps));
    }
}
