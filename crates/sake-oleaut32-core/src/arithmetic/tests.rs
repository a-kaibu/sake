use proptest::prelude::*;
use sake_variant::locale::Locale;
use sake_winapi::guest::Va;
use sake_winapi::portable::VariantAt;

use super::{var_add, var_neg, var_sub};
use crate::fixture::Fake;
use crate::safearray::S_OK;
use crate::variant::{Speaking, Stored};

/// VARIANT の置き場所。
const PLACES: (Va, Va, Va) = (Va::new(0x100), Va::new(0x200), Va::new(0x300));
/// VT_I4。
const LONG: u16 = 3;

fn put(machine: &mut Fake, at: Va, value: i16) {
    let words = [u32::from(LONG), 0, i32::from(value).cast_unsigned(), 0];
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    machine.guest().write(at, &bytes).unwrap();
}

fn number(machine: &mut Fake, at: Va) -> i32 {
    Stored::read(&mut machine.guest(), at).unwrap().data[0].cast_signed()
}

fn triple() -> (VariantAt, VariantAt, VariantAt) {
    let (first, second, to) = PLACES;
    (VariantAt::narrow(first), VariantAt::narrow(second), VariantAt::narrow(to))
}

fn speaking(machine: &mut Fake) -> Speaking<'_> {
    Speaking { machine, default: Locale::English }
}

proptest! {
    #[test]
    fn adding_and_subtracting_small_numbers(left: i16, right: i16) {
        let mut machine = Fake::new();
        let (first, second, to) = PLACES;
        put(&mut machine, first, left);
        put(&mut machine, second, right);
        prop_assert_eq!(var_add(speaking(&mut machine), triple()).unwrap().value, S_OK);
        prop_assert_eq!(number(&mut machine, to), i32::from(left).wrapping_add(i32::from(right)));
        var_sub(speaking(&mut machine), triple()).unwrap();
        prop_assert_eq!(number(&mut machine, to), i32::from(left).wrapping_sub(i32::from(right)));
    }

    #[test]
    fn negating_twice_is_the_number(value in -30000_i16..30000) {
        let mut machine = Fake::new();
        let (first, second, _) = PLACES;
        put(&mut machine, first, value);
        var_neg(speaking(&mut machine), (VariantAt::narrow(first), VariantAt::narrow(second))).unwrap();
        var_neg(speaking(&mut machine), (VariantAt::narrow(second), VariantAt::narrow(first))).unwrap();
        prop_assert_eq!(number(&mut machine, first), i32::from(value));
    }
}
