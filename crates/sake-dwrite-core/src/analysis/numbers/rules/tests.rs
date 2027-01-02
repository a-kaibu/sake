use proptest::prelude::*;

use super::{Digits, Effect, LOCALES, Mark, Script, digits_of, effect_of, in_context, runs};

fn units(name: &str) -> Vec<u16> {
    name.encode_utf16().collect()
}

proptest! {
    #[test]
    fn a_name_takes_the_rule_of_its_language(at in 0..LOCALES.len(), method in 0_u32..6, suffix in "(-zz|_Zz)?") {
        let (name, methods) = LOCALES.get(at).copied().ok_or_else(|| TestCaseError::fail("表の外"))?;
        let expected = match method {
            0 => methods.first(),
            1 => methods.get(1),
            3 => methods.get(2),
            4 => methods.get(3),
            _ => Some(&Digits::Keep),
        };
        prop_assert_eq!(Some(&digits_of(method, &units(name))), expected);
        let longer = format!("{name}{suffix}");
        prop_assert_eq!(Some(&digits_of(method, &units(&longer))), expected);
    }

    #[test]
    fn separators_reset_the_context(point in prop_oneof![0_u32..0x100, 0x2000_u32..0x2070, 0_u32..0x11_0000]) {
        let reset = matches!(point, 0x0A..=0x0D | 0x85 | 0x2028 | 0x2029);
        prop_assert_eq!(effect_of(point) == Effect::Reset, reset);
    }

    #[test]
    fn the_context_follows_the_last_strong_letter(rtl: bool, thai: bool) {
        let script = if thai { Script::Thai } else { Script::Arabic };
        prop_assert_eq!(in_context(script, None, rtl), thai || rtl);
        prop_assert!(in_context(script, Some(Mark::Letter(script)), rtl));
        prop_assert!(!in_context(script, Some(Mark::Letter(Script::Unlettered)), rtl));
        prop_assert!(in_context(script, Some(Mark::RightToLeft), rtl));
        prop_assert_eq!(in_context(script, Some(Mark::LeftToRight), rtl), thai);
    }

    #[test]
    fn runs_stay_in_the_chunk(text in prop::collection::vec(prop_oneof![Just(0x31_u16), Just(0x25), Just(0x2E), Just(0x627), Just(0x61), Just(0xD800), Just(0xDC00), Just(0x2029)], 0..12), from in 0_usize..12, length in 0_usize..12, rtl: bool) {
        let from = from.min(text.len());
        let chunk = from..from.saturating_add(length).min(text.len());
        let mut mark = None;
        let mut end = chunk.start;
        for (start, length) in runs(&text, chunk.clone(), Digits::All, rtl, &mut mark) {
            prop_assert!(start >= end && length > 0);
            end = start.saturating_add(length);
        }
        prop_assert!(end <= chunk.end);
    }
}
