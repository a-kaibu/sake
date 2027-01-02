//! 始めのページの題名の照らし合わせの性質。

use proptest::prelude::*;

use super::{Match, Text, chosen, compare};

fn text(value: &str, wide: bool) -> Text {
    Text { units: value.encode_utf16().collect(), wide }
}

proptest! {
    #[test]
    fn ascii_names_ignore_case(name in "[ -~]{0,8}", wide: bool) {
        prop_assert_eq!(compare(&text(&name.to_ascii_uppercase(), wide), &text(&name.to_ascii_lowercase(), true)), Match::Same);
        prop_assert_eq!(compare(&text(&name, wide), &text(&format!("{name}x"), wide)), Match::Different);
    }

    #[test]
    fn other_names_need_the_same_units(name in "[a-z]{0,4}é", wide: bool) {
        prop_assert_eq!(compare(&text(&name, wide), &text(&name, wide)), Match::Same);
        prop_assert_eq!(compare(&text(&name, wide), &text(&name, !wide)), Match::Unmeasured);
    }

    #[test]
    fn the_last_same_title_starts(flags in proptest::collection::vec(any::<bool>(), 0..8)) {
        let titles: Vec<Text> = flags.iter().map(|&same| text(if same { "Beta" } else { "Alpha" }, false)).collect();
        let last = (0_u32..).zip(&flags).filter(|(_, same)| **same).last().map(|(index, _)| index);
        prop_assert_eq!(chosen(&text("beta", false), &titles), Some(last.unwrap_or_default()));
    }
}
