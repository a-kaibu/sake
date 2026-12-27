use proptest::prelude::*;

use super::*;

fn kinds() -> impl Strategy<Value = Kind> {
    prop_oneof![Just(Kind::Sticky), Just(Kind::Toggle), Just(Kind::Filter)]
}

proptest! {
    #[test]
    fn reading_follows_the_sizes(kind in kinds(), param in 0u32..40, size in 0u32..40, number in 0u32..0x50) {
        let keys = AccessKeys::default();
        let most = struct_size(kind);
        let asked = Sizes { param, size };
        let fitting = size == most && (param == 0 || param == size);
        prop_assert_eq!(fits(kind, asked), fitting);
        match keys.read(kind, asked) {
            Some(reading) => {
                prop_assert_eq!(reading.ok, fitting);
                if fitting {
                    prop_assert_eq!(reading.words.as_slice(), keys.words(kind));
                } else {
                    let zeroed = reading.words.iter().all(|&word| word == 0);
                    prop_assert!(zeroed);
                }
            }
            None => prop_assert!((param > most) != (size > most)),
        }
        let known = matches!(number, 0x32..=0x35 | 0x3A | 0x3B);
        prop_assert_eq!(action(number).is_some(), known);
    }

    #[test]
    fn writing_changes_only_that_setting(kind in kinds(), other in kinds(), words in prop::collection::vec(any::<u32>(), 0..8)) {
        let start = AccessKeys::default();
        let mut keys = start;
        keys.set(kind, &words);
        let count = start.words(kind).len().min(words.len());
        prop_assert_eq!(keys.words(kind).get(..count), words.get(..count));
        prop_assert_eq!(keys.words(kind).get(count..), start.words(kind).get(count..));
        if other != kind {
            prop_assert_eq!(keys.words(other), start.words(other));
        }
    }
}
