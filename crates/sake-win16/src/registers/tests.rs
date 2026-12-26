//! 手続きの返す値の性質。

use proptest::prelude::*;

use super::Answered;

proptest! {
    #[test]
    fn an_answer_reads_the_low_words(ax: u32, dx: u32) {
        let answered = Answered { ax, dx };
        let [low_0, low_1, ..] = ax.to_le_bytes();
        let [high_0, high_1, ..] = dx.to_le_bytes();
        let long = answered.long();
        let word = answered.word();
        prop_assert_eq!(long.to_le_bytes(), [low_0, low_1, high_0, high_1]);
        prop_assert_eq!(word.to_le_bytes(), [low_0, low_1, 0, 0]);
    }
}
