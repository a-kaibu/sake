use sake_winapi::encoding::Encoding;
use proptest::prelude::*;

use super::{Environment, Placed, Text};
use crate::codepage::CodePage;

proptest! {
    /// どの順に入れて消しても、大文字にした名前が同じ変数は一つで、引けば最後に入れた値になる。
    #[test]
    fn set_keeps_one_variable_per_folded_name(steps in prop::collection::vec(("[a-cA-C\u{e9}\u{c9}\u{3042}]{1,2}", prop::option::of("[x\u{3042}]{0,2}")), 0..12)) {
        let mut environment = Environment::default();
        let mut model = sake_ordered::BTreeMap::new();
        for (name, value) in steps {
            let units: Vec<u16> = name.encode_utf16().collect();
            let text = Text::from_units(units.clone(), CodePage::Western).unwrap();
            let held = value.map(|value| Text::from_units(value.encode_utf16().collect(), CodePage::Western).unwrap());
            environment.set(text, held.clone(), CodePage::Western).unwrap();
            match held {
                Some(held) => model.insert(Text::folded(&units), held.units),
                None => model.remove(&Text::folded(&units)),
            };
        }
        let found: Vec<(Vec<u16>, Vec<u16>)> = environment.entries(CodePage::Western).unwrap().into_iter().map(|entry| (Text::folded(&entry.name.units), entry.value.units)).collect();
        prop_assert_eq!(found, model.into_iter().collect::<Vec<_>>());
    }

    #[test]
    fn the_blocks_and_values_follow_the_variables(name in "[A-C]{1,3}", value in "[x-z]{0,3}") {
        let mut environment = Environment::default();
        prop_assert_eq!(environment.block(CodePage::Western), Ok(vec![0, 0]));
        prop_assert_eq!(environment.wide_block(CodePage::Western), Ok(vec![0, 0]));
        let text = |s: &str| Text::from_bytes(s.as_bytes().to_vec(), CodePage::Western).unwrap();
        environment.set(text(&name), Some(text(&value)), CodePage::Western).unwrap();
        let joined = format!("{name}={value}\0\0");
        prop_assert_eq!(environment.block(CodePage::Western), Ok(joined.clone().into_bytes()));
        prop_assert_eq!(environment.wide_block(CodePage::Western), Ok(joined.encode_utf16().collect::<Vec<_>>()));
        prop_assert_eq!(environment.value(name.to_ascii_lowercase().as_bytes(), CodePage::Western), Ok(Some(value.clone().into_bytes())));
        prop_assert_eq!(environment.inherited().block(CodePage::Western), environment.block(CodePage::Western));
        let units: Vec<u16> = name.encode_utf16().collect();
        prop_assert_eq!(environment.find(&units, CodePage::Western).unwrap().map(|entry| entry.value.bytes), Some(value.into_bytes()));
    }

    #[test]
    fn placed_blocks_are_freed_once(base in any::<u32>(), len in 1u32..100, wide in any::<bool>()) {
        let (form, other) = if wide { (Encoding::Wide, Encoding::Ansi) } else { (Encoding::Ansi, Encoding::Wide) };
        let mut environment = Environment::default();
        environment.placed(form, Placed { base, len });
        prop_assert!(environment.holds(form, base));
        prop_assert!(!environment.holds(other, base));
        prop_assert!(!environment.inherited().holds(form, base));
        prop_assert!(!environment.freed(other, base));
        prop_assert!(environment.freed(form, base));
        prop_assert!(!environment.freed(form, base));
    }
}
