//! 混ぜる状態の、覆いの作り方。

use super::word;

/// 混ぜる状態の語が、出力の 0 番のアルファから覆いを作るか。
///
/// # 契約
/// - 後: 先頭の語 (AlphaToCoverageEnable) が 0 でなければ真 @test(the_first_word_asks_for_alpha_coverage)
#[must_use]
pub fn alpha_to_coverage(words: &[u32]) -> bool {
    word(words, 0) != 0
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::alpha_to_coverage;

    proptest! {
        #[test]
        fn the_first_word_asks_for_alpha_coverage(words in proptest::collection::vec(0u32..3, 0..4)) {
            prop_assert_eq!(alpha_to_coverage(&words), words.first().is_some_and(|first| *first != 0));
        }
    }
}
