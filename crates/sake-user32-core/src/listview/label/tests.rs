use proptest::prelude::*;

use super::{text_start, text_width};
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

proptest! {
    /// 像の後ろの文字は、像の幅だけ右にずれる。
    #[test]
    fn the_text_starts_after_the_image(icon in 0_u32..1000) {
        prop_assert_eq!(text_start(icon), text_start(0).saturating_add(icon));
        prop_assert_eq!(text_start(0), 2);
    }

    /// 一字ずつの和は、広い数で足した和と同じで、収まらなければ答えない。
    #[test]
    fn letter_widths_add_up(letters in proptest::collection::vec(prop_oneof![0_i32..100, Just(i32::MAX)], 0..5)) {
        let wide: i64 = letters.iter().map(|&letter| i64::from(letter)).sum();
        prop_assert_eq!(text_width(&letters), i32::try_from(wide).ok());
    }
}
