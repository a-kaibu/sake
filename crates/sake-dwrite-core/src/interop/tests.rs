use proptest::prelude::*;

use super::*;
use crate::collections::Model;

#[test]
fn every_measured_step_is_one_font() {
    for (name, steps) in NAMES {
        for (italic, steps) in steps.iter().enumerate() {
            let mut before = None;
            for step in *steps {
                let Some(found) = step.found else { continue };
                let look = resolved(found, before);
                assert!(look.is_some(), "{name} {italic} {}", step.from);
                before = look.map(|look| look.row);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn a_simulation_changes_the_logfont(family in any::<prop::sample::Index>(), font in any::<prop::sample::Index>()) {
        let family = &WESTERN.shapes[family.index(WESTERN.shapes.len())];
        let row = family.fonts[font.index(family.fonts.len())];
        let plain = logfont(Look { row, added: 0 }).unwrap();
        let bold = logfont(Look { row, added: BOLD }).unwrap();
        let slanted = logfont(Look { row, added: OBLIQUE }).unwrap();
        prop_assert_eq!(bold, Logfont { weight: plain.weight.checked_add(EMBOLDENED).unwrap(), ..plain });
        prop_assert_eq!(slanted, Logfont { italic: 1, ..plain });
    }

    #[test]
    fn a_chosen_font_is_found_without_regard_to_case(at in any::<prop::sample::Index>(), weight: i32, italic: bool) {
        let (name, _) = NAMES[at.index(NAMES.len())];
        let units: Vec<u16> = name.encode_utf16().take(LONGEST).collect();
        let upper: Vec<u16> = units.iter().map(|&unit| sake_kernel32_core::ctype::upper(unit)).collect();
        if upper.iter().map(|&unit| lower(unit)).eq(units.iter().map(|&unit| lower(unit))) {
            prop_assert_eq!(chosen(&units, weight, italic), chosen(&upper, weight, italic));
        }
    }
}

#[test]
fn a_chosen_font_is_in_the_system_collection() {
    for (name, steps) in NAMES {
        let units: Vec<u16> = name.encode_utf16().take(LONGEST).collect();
        for (italic, steps) in steps.iter().enumerate() {
            for step in *steps {
                let Some(look) = chosen(&units, i32::from(step.from), italic == 1) else { continue };
                for renewed in [false, true] {
                    assert!(placed(&WESTERN, (Model::Shapes, renewed), look).is_some(), "{name} {italic} {}", step.from);
                }
            }
        }
    }
}
