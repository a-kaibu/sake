use proptest::prelude::*;

use super::Priority;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn thread_priority_words_round_trip(word in prop_oneof![(-20i32..20).prop_map(i32::cast_unsigned), any::<u32>()]) {
        // SetThreadPriority で置ける語は 7 つ。"Audio" の 13 は置けない。
        let known = matches!(word.cast_signed(), -15 | -2..=2 | 15);
        match Priority::of(word) {
            Some(priority) => prop_assert!(known && priority.word() == word && Priority::ALL.contains(&priority)),
            None => prop_assert!(!known),
        }
    }
}
