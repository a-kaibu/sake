//! 読んだ部品の表の性質。

use proptest::prelude::*;

use super::Listed;

fn listed() -> impl Strategy<Value = Listed> {
    prop_oneof![Just(Listed::Nothing), Just(Listed::Converters), Just(Listed::Everything)]
}

proptest! {
    #[test]
    fn reaching_only_goes_forward(from in listed(), to in listed()) {
        let mut at = from;
        prop_assert_eq!(at.reach(to), from < to);
        prop_assert_eq!(at, from.max(to));
        prop_assert!(!at.reach(to));
    }
}
