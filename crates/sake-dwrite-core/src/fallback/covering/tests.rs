use proptest::prelude::*;

use super::*;
use crate::fallback::WESTERN_FALLBACK;
use crate::matching::Shape;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn an_empty_locale_is_the_user_s(japanese in any::<bool>()) {
        let user = if japanese { Tongue::Japanese } else { Tongue::Other };
        prop_assert_eq!(tongue_of(user, Vec::new()), Some(user));
        prop_assert_eq!(tongue_of(user, "ja-JP".encode_utf16().collect()), Some(Tongue::Japanese));
        prop_assert_eq!(tongue_of(user, vec![0x20]), None);
    }

    #[test]
    fn a_cover_stays_inside_the_range(text in prop::collection::vec(any::<u16>(), 1..8)) {
        let answers = [text.clone()];
        let wish = Wish { base: None, wanted: Shape { weight: 400, stretch: 5, style: 0 }, tongue: Some(Spoken { tongue: Tongue::Other, reach: text.len() }), length: text.len(), answers: &answers };
        let lookup = Lookup { tables: &WESTERN_FALLBACK, files: &[], rows: &[] };
        if let Ok(Some((to, _))) = covering(lookup, wish) {
            prop_assert!(to <= text.len());
        }
    }
}
