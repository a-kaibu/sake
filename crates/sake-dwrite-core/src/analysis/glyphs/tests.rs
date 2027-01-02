use super::rules::{Held, Traits, attaches, glyph_holding, glyph_word, last_units, mirrored, unit_words, white, widthless};
use super::place::joined;
use super::{E_INVALIDARG, tag_of};
use super::get::get_glyphs;
use super::place::get_glyph_placements;
use crate::collections::tests::every_font;
use crate::faces::calls::tests::{Held as Face, OUT, glyphs, memory};
use crate::fonts::Look;
use sake_winapi::args::{Bool32, ComObject, DataLength, SingleBits};
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use proptest::prelude::*;
use sake_shape::Placed;

fn held_segoe() -> Face {
    let row = every_font().into_iter().find(|row| row.simulations == 0 && row.path.to_ascii_lowercase().ends_with("segoeui.ttf")).unwrap();
    Face(Look { row, added: 0 })
}

#[test]
fn marks_and_the_joiner_attach() {
    assert!([0x301, 0x903, 0x200D, 0xE_0100, 0x3099].iter().all(|point| attaches(*point)));
    assert!([0x61, 0x200C, 0xE33, 0x20].iter().all(|point| !attaches(*point)));
}

#[test]
fn the_listed_characters_have_no_width() {
    assert!([0x34F, 0x200B, 0x200F, 0xFEFF, 0x180B].iter().all(|point| widthless(*point)));
    assert!([0x2060, 0x202A, 0xFE0F, 0x20].iter().all(|point| !widthless(*point)));
}

#[test]
fn white_space_is_justified_as_blank() {
    assert!([0x9, 0x20, 0x85, 0x3000].iter().all(|point| white(*point)));
    assert!(!white(0x200B));
}

#[test]
fn brackets_are_mirrored() {
    assert_eq!([mirrored(0x28), mirrored(0x29), mirrored(0xAB), mirrored(0x300C)], [0x29, 0x28, 0xBB, 0x300D]);
    assert_eq!(mirrored(0x61), 0x61);
}

#[test]
fn a_positioned_glyph_cannot_be_broken_after() {
    let none = Placed { kern: 0, right: 0, up: 0 };
    let kerned = Placed { kern: -40, ..none };
    let attached = Placed { right: -5, ..none };
    assert_eq!(joined(&[4, 4, 4], &[65, 86, 65], &[1, 1, 1], &[kerned, none, none]), vec![0, 4, 4]);
    assert_eq!(joined(&[4, 4], &[120, 0x301], &[1, 1], &[none, attached]), vec![0, 4]);
}

proptest! {
    #[test]
    fn only_the_measured_scripts_have_tags(script: u16) {
        let tag = tag_of(script);
        prop_assert_eq!(tag.is_some(), [0, 1, 22, 30, 33, 37, 44, 49].contains(&script));
    }

    #[test]
    fn marks_attach_only_past_the_ascii_range(point in 0_u32..0x80) {
        prop_assert!(!attaches(point));
        prop_assert_eq!(mirrored(mirrored(point)), point);
    }

    #[test]
    fn a_missing_text_or_script_is_invalid(face in 1_u32..8, sideways: bool) {
        let table = held_segoe();
        let mut memory = memory();
        let none = Va::new(0);
        let get = (ComObject(1), none, DataLength(1), ComObject(face), Bool32(u32::from(sideways)), Bool32(0), Va::new(OUT), none, ComObject(0), none, none, DataLength(0), DataLength(1), none, none, none, none, Va::new(OUT));
        prop_assert_eq!(get_glyphs(glyphs(&table, &[], &mut memory), get), Ok(Answer::new(E_INVALIDARG)));
        let place = (ComObject(1), Va::new(OUT), none, none, DataLength(1), none, none, DataLength(0), ComObject(face), SingleBits(0), Bool32(u32::from(sideways)), Bool32(0), none, none, none, none, DataLength(0), none, none);
        prop_assert_eq!(get_glyph_placements(glyphs(&table, &[], &mut memory), place), Ok(Answer::new(E_INVALIDARG)));
    }

    #[test]
    fn the_glyph_word_follows_the_traits(starts: bool, widthless: bool, mark: bool, white: bool, composed in 0_u16..8) {
        let word = glyph_word(Traits { starts, widthless, mark, white, composed });
        prop_assert_eq!(word >> 8, composed);
        prop_assert_eq!(word & 0xF != 0, starts && !widthless);
        prop_assert_eq!(word & 0x40 != 0, mark || widthless);
    }

    #[test]
    fn only_the_last_unit_of_a_glyph_may_break(points in proptest::collection::vec(0x20_u32..0x2_0000, 0..8), last in proptest::collection::vec(any::<bool>(), 8)) {
        let words = unit_words(&points, &last);
        prop_assert_eq!(words.len(), points.iter().map(|point| if *point > 0xFFFF { 2 } else { 1 }).sum::<usize>());
        prop_assert!(words.iter().all(|word| matches!(word, 0 | 4 | 5)));
    }

    #[test]
    fn the_units_of_each_glyph_follow_the_composed_counts(points in proptest::collection::vec(0x20_u32..0x2_0000, 0..8), composed in proptest::collection::vec(1_u16..3, 0..8)) {
        let found = last_units(&points, &composed);
        prop_assert_eq!(found.len(), composed.len());
        let units: usize = points.iter().map(|point| if *point > 0xFFFF { 2 } else { 1 }).sum();
        prop_assert!(found.iter().flatten().all(|at| *at < units));
    }

    #[test]
    fn a_cluster_maps_to_the_glyph_that_holds_its_first_character(counts in proptest::collection::vec(1_usize..4, 1..6)) {
        let mut first = 0;
        let held: Vec<Held> = counts.iter().map(|count| { let held = Held { first, count: *count }; first = first.saturating_add(*count); held }).collect();
        for (number, held_one) in held.iter().enumerate() {
            prop_assert_eq!(glyph_holding(&held, held_one.first), number);
        }
    }
}
