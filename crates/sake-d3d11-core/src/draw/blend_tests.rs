//! 描く先ごとの混ぜ方の性質。

use proptest::collection::vec;
use proptest::prelude::{any, prop_assert_eq, proptest};

proptest! {
    /// 口の混ぜ方は、0 番の口の位置に置かれる。
    #[test]
    fn a_targets_blend_moves_to_the_first_place(words in vec(any::<u32>(), 82), target in 0usize..8) {
        let own = super::for_target(&words, target);
        let from = target.saturating_mul(10).saturating_add(2);
        prop_assert_eq!(own.get(..2), words.get(..2));
        prop_assert_eq!(own.get(2..), words.get(from..from.saturating_add(10)));
    }
}

#[test]
fn the_first_word_asks_for_alpha_coverage() {
    assert_eq!([&[][..], &[0, 1], &[1, 0]].map(super::alpha_to_coverage), [false, false, true]);
}
