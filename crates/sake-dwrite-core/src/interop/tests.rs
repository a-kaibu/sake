use proptest::prelude::*;

use super::*;
use crate::collections::Model;
use crate::fonts::{JAPANESE, WESTERN};

const MACHINES: [&Collections; 2] = [&WESTERN, &JAPANESE];

#[test]
fn every_font_of_a_machine_has_a_logfont() {
    for machine in MACHINES {
        let gdi = gdi(machine);
        let counts: Vec<usize> = gdi.families.iter().map(|family| family.fonts.len()).collect();
        assert_eq!(counts, gdi.converted.iter().map(|family| family.len()).collect::<Vec<_>>());
    }
}

#[test]
fn every_measured_step_is_one_font() {
    for machine in MACHINES {
        let gdi = gdi(machine);
        for (name, steps) in gdi.names {
            for (italic, steps) in steps.iter().enumerate() {
                let mut before = None;
                for step in *steps {
                    let Some(found) = step.found else { continue };
                    let look = resolved(gdi, found, before);
                    assert!(look.is_some(), "{name} {italic} {}", step.from);
                    before = look.map(|look| look.row);
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn a_simulation_changes_the_logfont(at in 0_usize..2, family in any::<prop::sample::Index>(), font in any::<prop::sample::Index>()) {
        let machine = MACHINES[at];
        let family = &machine.shapes[family.index(machine.shapes.len())];
        let row = family.fonts[font.index(family.fonts.len())];
        let plain = logfont(machine, Look { row, added: 0 }).unwrap();
        let bold = logfont(machine, Look { row, added: BOLD }).unwrap();
        let slanted = logfont(machine, Look { row, added: OBLIQUE }).unwrap();
        prop_assert_eq!(bold, Logfont { weight: plain.weight.checked_add(EMBOLDENED).unwrap(), ..plain });
        prop_assert_eq!(slanted, Logfont { italic: 1, ..plain });
    }

    #[test]
    fn a_chosen_font_is_found_without_regard_to_case(at in any::<prop::sample::Index>(), on in 0_usize..2, weight: i32, italic: bool) {
        let machine = MACHINES[on];
        let names = gdi(machine).names;
        let (name, _) = names[at.index(names.len())];
        let units: Vec<u16> = name.encode_utf16().take(LONGEST).collect();
        let upper: Vec<u16> = units.iter().map(|&unit| sake_kernel32_core::ctype::upper(unit)).collect();
        if upper.iter().map(|&unit| lower(unit)).eq(units.iter().map(|&unit| lower(unit))) {
            prop_assert_eq!(chosen(machine, &units, weight, italic), chosen(machine, &upper, weight, italic));
        }
    }
}

#[test]
fn a_chosen_font_is_in_the_system_collection() {
    for machine in MACHINES {
        for (name, steps) in gdi(machine).names {
            let units: Vec<u16> = name.encode_utf16().take(LONGEST).collect();
            for (italic, steps) in steps.iter().enumerate() {
                for step in *steps {
                    let Some(look) = chosen(machine, &units, i32::from(step.from), italic == 1) else { continue };
                    for renewed in [false, true] {
                        assert!(placed(machine, (Model::Shapes, renewed), look).is_some(), "{name} {italic} {}", step.from);
                    }
                }
            }
        }
    }
}
