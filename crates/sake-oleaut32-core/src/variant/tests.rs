use proptest::prelude::*;
use sake_variant::Refused;
use sake_variant::locale::Locale;
use sake_winapi::args::LocaleNumber;
use sake_winapi::guest::Va;

use super::{DATA, Speaking, Stored, converted, locale, plain, reached, refused};
use crate::change::{Asked, BYREF, Content, DECIMAL, Scalar, TEXT};
use crate::fixture::Fake;
use crate::safearray::Fail;

/// VARIANT の置き場所。
const AT: Va = Va::new(0x100);
/// 参照の先の置き場所。
const BEHIND: Va = Va::new(0x200);
/// VT_I4。
const LONG: u16 = 3;

fn put(machine: &mut Fake, at: Va, words: [u32; 4]) {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    machine.guest().write(at, &bytes).unwrap();
}

proptest! {
    #[test]
    fn a_stored_value_keeps_its_words(words: [u32; 4]) {
        let mut machine = Fake::new();
        put(&mut machine, AT, words);
        let value = Stored::read(&mut machine.guest(), AT).unwrap();
        prop_assert_eq!(value.words.0, words);
        prop_assert_eq!(value.data, [words[2], words[3]]);
    }

    #[test]
    fn a_value_refers_to_its_own_data(kind in 0_u16..0x40) {
        let mut machine = Fake::new();
        put(&mut machine, AT, [u32::from(kind), 0, 0, 0]);
        let value = Stored::read(&mut machine.guest(), AT).unwrap();
        let expected = if kind == DECIMAL { AT.get() } else { AT.get().wrapping_add(DATA) };
        prop_assert_eq!(value.own(AT).at, expected);
    }

    #[test]
    fn a_reference_reaches_the_value_behind_it(number: u32) {
        let mut machine = Fake::new();
        put(&mut machine, BEHIND, [number, 0, 0, 0]);
        put(&mut machine, AT, [u32::from(LONG | BYREF), 0, BEHIND.get(), 0]);
        let value = Stored::read(&mut machine.guest(), AT).unwrap();
        let (kind, content) = reached(&mut machine.guest(), value, AT).unwrap();
        prop_assert_eq!(kind, LONG);
        let bits = matches!(content, Content::Bits(_, bits) if bits == u64::from(number));
        prop_assert!(bits);
    }

    #[test]
    fn a_number_read_from_its_spelling_is_the_number(number: i32) {
        let mut machine = Fake::new();
        let mut speaking = Speaking { machine: &mut machine, default: Locale::English };
        let written = plain(&mut speaking, Content::Bits(sake_variant::amount::Kind::Whole(sake_variant::amount::Whole::Long), u64::from(number.cast_unsigned())), LONG, Asked { kind: TEXT, flags: 0, locale: 0 }).unwrap();
        let read = plain(&mut speaking, Content::Text(Some(written[2])), TEXT, Asked { kind: LONG, flags: 0, locale: 0 }).unwrap();
        prop_assert_eq!(read[2], number.cast_unsigned());
    }

    #[test]
    fn a_default_property_is_not_converted(kind in 0_u16..32) {
        let mut machine = Fake::new();
        let mut speaking = Speaking { machine: &mut machine, default: Locale::English };
        let done = converted(&mut speaking, Scalar::DefaultProperty, kind, Asked { kind: LONG, flags: 0, locale: 0 });
        prop_assert!(done.is_err());
    }

    #[test]
    fn unmeasured_locales_are_refused(id in 0x1_0000..u32::MAX) {
        prop_assert!(locale(Locale::Japanese, LocaleNumber(id)).is_err());
    }

    #[test]
    fn refusals_are_failures_or_unmeasured_uses(which in 0_usize..4) {
        let reason = [Refused::Mismatch, Refused::Overflow, Refused::DivideByZero, Refused::Invalid][which];
        let failed = matches!(refused(reason), Fail::Code(code) if code >= 0x8000_0000);
        prop_assert!(failed);
    }
}
