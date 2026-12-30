//! コードページと地域が使えるかの性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{CodePageNumber, Flags, LocaleNumber};
use sake_winapi::guest::Guest;
use sake_winapi::step::Answer;

use super::{is_valid_code_page, is_valid_locale, measured_locale_validity, measured_validity};

proptest! {
    #[test]
    fn only_measured_numbers_are_answered(number in prop_oneof![any::<u32>(), 0_u32..1100], flags in 0_u32..5) {
        let mut memory = BTreeMap::<u32, u8>::default();
        let page = is_valid_code_page(Guest::sole(&mut memory), (CodePageNumber(number),));
        prop_assert_eq!(page.ok(), measured_validity(number).map(|valid| Answer::new(u32::from(valid))));
        let locale = is_valid_locale(Guest::sole(&mut memory), (LocaleNumber(number), Flags(flags)));
        prop_assert_eq!(locale.ok(), measured_locale_validity(LocaleNumber(number), Flags(flags)).map(|valid| Answer::new(u32::from(valid))));
    }
}
