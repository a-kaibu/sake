use proptest::prelude::*;

use super::{Copied, copied_narrow, copied_wide, decoded, encoded};
use crate::console::{Console, Consoles};

proptest! {
    /// W の入れ物は、入るだけの単位と 0 を持ち、長さは題名の全体。
    #[test]
    fn wide_titles_are_cut_with_a_terminator(units in proptest::collection::vec(1u16..0xD800, 0..20), size in 0usize..24) {
        let Copied { bytes, length } = copied_wide(&units, size);
        if size == 0 {
            prop_assert!(bytes.is_empty() && length == 0);
        } else {
            prop_assert_eq!(length, units.len());
            let kept: Vec<u8> = units.iter().take(size.saturating_sub(1)).chain([&0]).flat_map(|unit| unit.to_le_bytes()).collect();
            prop_assert_eq!(bytes, kept);
        }
    }

    /// A の入れ物は、全てが入るときだけ題名を持つ。
    #[test]
    fn narrow_titles_are_all_or_nothing(title in proptest::collection::vec(1u8..=255, 0..20), size in 0usize..24) {
        let Copied { bytes, length } = copied_narrow(&title, size);
        prop_assert!(bytes.len() <= size);
        if !title.is_empty() && title.len() <= size {
            prop_assert_eq!(length, title.len());
            prop_assert!(bytes.starts_with(&title));
        } else {
            prop_assert_eq!(length, 0);
            prop_assert!(bytes.iter().all(|&byte| byte == 0));
        }
    }

    /// ASCII の題名は、扱うどのコードページでも変わらずに戻る。他のコードページは扱わない。
    #[test]
    fn bytes_come_back_in_every_page(text in "[ -~]{0,20}", page in prop_oneof![Just(932u32), Just(1252), Just(437), Just(65001)], other in 2000u32..3000) {
        let units = decoded(page, text.as_bytes());
        prop_assert!(units.is_ok());
        prop_assert_eq!(units.and_then(|units| encoded(page, &units)), Ok(text.clone().into_bytes()));
        prop_assert!(decoded(other, text.as_bytes()).is_err());
        prop_assert!(encoded(other, &[65]).is_err());
    }

    /// 題名はコンソールの物で、子は親の題名を見る。
    #[test]
    fn titles_are_kept_by_the_console(path in "[a-z]{1,12}", other in "[A-Z]{1,12}") {
        let mut consoles = Consoles::default();
        let mut parent = Console::default();
        parent.begin(3, &mut consoles, 437);
        parent.name_fresh(&mut consoles, &path);
        let mut child = parent.inherited();
        child.begin(3, &mut consoles, 437);
        child.name_fresh(&mut consoles, &other);
        let seen = child.screen(&mut consoles).and_then(|screen| screen.title.clone());
        prop_assert_eq!(seen, Some(path.encode_utf16().collect::<Vec<_>>()));
    }
}
