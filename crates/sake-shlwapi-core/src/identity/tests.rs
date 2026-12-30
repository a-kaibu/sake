//! IsOS の性質。

use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use sake_winapi::args::ValueType;
use sake_winapi::word::Word;

use super::{Asked, Caller, is_os};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn one_time_errors_happen_once(kinds in proptest::collection::vec(0..0x30u32, 1..20), wide in proptest::bool::ANY) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let known = [0x01, 0x03, 0x04, 0x07, 0x12, 0x13, 0x14, 0x19, 0x1A, 0x1E, 0x25, 0x28, 0x29, 0x2B];
        let mut asked = Asked::default();
        let mut seen = Vec::new();
        for kind in kinds {
            let answer = is_os(Caller { asked: &mut asked, word }, (ValueType(kind),)).unwrap();
            prop_assert_eq!(answer.value, u32::from(known.contains(&kind) && !(wide && kind == 0x1E)));
            let changes = kind == 0x23 || ((kind == 0x0E || kind == 0x1C) && !seen.contains(&kind));
            prop_assert_eq!(answer.error.is_some(), changes);
            seen.push(kind);
        }
    }
}
