use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn a_selection_ends_after_the_text_within_the_column(text in 0i32..400, column in 0u32..300, x in -5i32..320) {
        let label = Label { text, column };
        let right = label.right();
        let padded = if text == 0 { 49 } else { text.unsigned_abs().saturating_add(10) };
        prop_assert_eq!(right, padded.min(column));
        prop_assert_eq!(label.hit(x), x >= 2 && i64::from(x) < i64::from(right));
    }
}
