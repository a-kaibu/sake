use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn a_long_answer_keeps_its_64_bits(value: u64, narrow: u32) {
        let answer = Answer::wide(None, value);
        prop_assert_eq!(answer.long(), Some(value));
        prop_assert_eq!(u64::from(answer.value), value & u64::from(u32::MAX));
        prop_assert_eq!(Answer::new(narrow).long(), None);
    }
}
