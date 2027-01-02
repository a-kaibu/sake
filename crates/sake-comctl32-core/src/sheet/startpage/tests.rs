//! 始めのページの題名の照らし合わせの性質。

use proptest::prelude::*;
use sake_winapi::encoding::Encoding;

use super::{Match, Text, chosen, compare};

fn text(value: &str, encoding: Encoding) -> Text {
    Text { units: value.encode_utf16().collect(), encoding }
}

proptest! {
    #[test]
    fn ascii_names_ignore_case(name in "[ -~]{0,8}", encoding in prop::sample::select(vec![Encoding::Ansi, Encoding::Wide])) {
        prop_assert_eq!(compare(&text(&name.to_ascii_uppercase(), encoding), &text(&name.to_ascii_lowercase(), Encoding::Wide)), Match::Same);
        prop_assert_eq!(compare(&text(&name, encoding), &text(&format!("{name}x"), encoding)), Match::Different);
    }

    #[test]
    fn other_names_need_the_same_units(name in "[a-z]{0,4}é", encoding in prop::sample::select(vec![Encoding::Ansi, Encoding::Wide])) {
        prop_assert_eq!(compare(&text(&name, encoding), &text(&name, encoding)), Match::Same);
        prop_assert_eq!(compare(&text(&name, encoding), &text(&name, encoding.pick(Encoding::Wide, Encoding::Ansi))), Match::Unmeasured);
    }

    #[test]
    fn the_last_same_title_starts(flags in proptest::collection::vec(any::<bool>(), 0..8)) {
        let titles: Vec<Text> = flags.iter().map(|&same| text(if same { "Beta" } else { "Alpha" }, Encoding::Ansi)).collect();
        let last = (0_u32..).zip(&flags).filter(|(_, same)| **same).last().map(|(index, _)| index);
        prop_assert_eq!(chosen(&text("beta", Encoding::Ansi), &titles), Some(last.unwrap_or_default()));
    }
}
