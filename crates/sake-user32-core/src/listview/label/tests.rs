use proptest::prelude::*;

use super::*;
use crate::listview::scroll::Width;

proptest! {
    #[test]
    fn a_selection_ends_after_the_text_within_the_column(text in 0i32..400, column in 0u32..300, icon in 0u32..40, x in -5i32..320) {
        let label = Label { text, column, icon };
        let right = label.right();
        let padded = if text == 0 { 47 } else { text.unsigned_abs().saturating_add(8) };
        prop_assert_eq!(label.start(), icon.saturating_add(2));
        prop_assert_eq!(right, icon.saturating_add(2).saturating_add(padded).min(column));
        let inside = x >= 2 && i64::from(x) < i64::from(right);
        let expected = inside.then(|| if i64::from(x) < i64::from(icon.saturating_add(2)) { Part::Icon } else { Part::Label });
        prop_assert_eq!(label.part(x), expected);
    }
}

proptest! {
    #[test]
    fn a_miss_names_the_first_column_or_none(x in -5i32..700, widths in proptest::collection::vec(1u32..200, 1..4)) {
        let columns: Vec<Width> = widths.iter().map(|&width| Width(width)).collect();
        let total: u32 = widths.iter().sum();
        let found = missed(x, &columns);
        match u32::try_from(x) {
            Ok(x) if x >= total => prop_assert_eq!(found, Some(-1)),
            Ok(x) if x < widths.first().copied().unwrap_or(0) => prop_assert_eq!(found, Some(0)),
            Ok(_) | Err(_) => prop_assert_eq!(found, None),
        }
    }
}
