use proptest::prelude::*;
use sake_variant::locale::Locale;
use sake_winapi::args::{Flags, HighHalf, LocaleNumber, LowHalf, VariantBool};
use sake_winapi::guest::Va;

use super::{Speaking, locale, var_bstr_cat, var_bstr_from_bool, var_bstr_from_r8, var_parse_num_from_str};
use crate::bstr::shared::{contents, made};
use crate::fixture::Fake;
use crate::safearray::S_OK;

/// 置き場所。
const OUT: Va = Va::new(0x100);
/// NUMPARSE の置き場所。
const FIELDS: Va = Va::new(0x200);

fn speaking(machine: &mut Fake) -> Speaking<'_> {
    Speaking { machine, default: Locale::English }
}

fn placed(machine: &mut Fake) -> Va {
    Va::new(u32::from_le_bytes(machine.guest().read::<4>(OUT).unwrap()))
}

proptest! {
    #[test]
    fn joined_strings_hold_both_contents(left in prop::collection::vec(any::<u8>(), 0..32), right in prop::collection::vec(any::<u8>(), 0..32)) {
        let mut machine = Fake::new();
        let (first, second) = (made(&mut machine, &left).unwrap(), made(&mut machine, &right).unwrap());
        let answer = var_bstr_cat(speaking(&mut machine), (Va::new(first), Va::new(second), OUT)).unwrap();
        prop_assert_eq!(answer.value, S_OK);
        let string = placed(&mut machine);
        prop_assert_eq!(contents(&mut machine, string).unwrap(), [left, right].concat());
    }

    #[test]
    fn booleans_spell_by_their_low_half(value: u16) {
        let mut machine = Fake::new();
        var_bstr_from_bool(speaking(&mut machine), (VariantBool(u32::from(value)), LocaleNumber(0), Flags(0), OUT)).unwrap();
        let string = placed(&mut machine);
        let units: Vec<u8> = if value == 0 { "False" } else { "True" }.encode_utf16().flat_map(u16::to_le_bytes).collect();
        prop_assert_eq!(contents(&mut machine, string).unwrap(), units);
    }

    #[test]
    fn whole_doubles_spell_their_digits(value: i32) {
        let mut machine = Fake::new();
        let [a, b, c, d, e, f, g, h] = f64::from(value).to_bits().to_le_bytes();
        let halves = (LowHalf(u32::from_le_bytes([a, b, c, d])), HighHalf(u32::from_le_bytes([e, f, g, h])));
        var_bstr_from_r8(speaking(&mut machine), (halves.0, halves.1, LocaleNumber(0), Flags(0), OUT)).unwrap();
        let string = placed(&mut machine);
        let units: Vec<u8> = value.to_string().encode_utf16().flat_map(u16::to_le_bytes).collect();
        prop_assert_eq!(contents(&mut machine, string).unwrap(), units);
    }

    #[test]
    fn a_null_text_clears_the_fields(words: [u32; 2]) {
        let mut machine = Fake::new();
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        machine.guest().write(FIELDS, &bytes).unwrap();
        var_parse_num_from_str(speaking(&mut machine), (Va::new(0), LocaleNumber(0), Flags(0), FIELDS, OUT)).unwrap();
        prop_assert_eq!(machine.read(FIELDS.get(), 4), vec![0; 4]);
        prop_assert_eq!(machine.read(FIELDS.get().wrapping_add(8), 16), vec![0; 16]);
    }

    #[test]
    fn unmeasured_locales_are_refused(id in 0x1_0000..u32::MAX) {
        prop_assert!(locale(Locale::Japanese, LocaleNumber(id)).is_err());
    }
}
