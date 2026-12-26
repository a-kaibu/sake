use proptest::prelude::*;

use super::{Layout, Sizing, sizing};

/// NONCLIENTMETRICSA の語数。
const ANSI: Layout = Layout { words: 86, also_refused: None };
/// NONCLIENTMETRICSW の語数と、断る A 版の大きさ。
const WIDE: Layout = Layout { words: 126, also_refused: Some(344) };

#[test]
fn each_version_takes_its_two_sizes() {
    assert_eq!(sizing(344, ANSI), Sizing::Words(86));
    assert_eq!(sizing(340, ANSI), Sizing::Words(85));
    assert_eq!(sizing(504, WIDE), Sizing::Words(126));
    assert_eq!(sizing(500, WIDE), Sizing::Words(125));
    assert_eq!(sizing(344, WIDE), Sizing::Refused);
}

proptest! {
    #[test]
    fn a_size_is_measured_only_at_the_current_and_older_layouts(size in 0_u32..1024, words in 2_u32..200) {
        let layout = Layout { words, also_refused: None };
        let answer = sizing(size, layout);
        let current = words.saturating_mul(4);
        let accepted = size == current || size == current.saturating_sub(4);
        prop_assert_eq!(matches!(answer, Sizing::Words(_)), accepted);
        if let Sizing::Words(count) = answer {
            prop_assert_eq!(count.saturating_mul(4), size);
        }
        let refused = !accepted && (size == 0 || size == 100);
        prop_assert_eq!(answer == Sizing::Refused, refused);
    }
}
