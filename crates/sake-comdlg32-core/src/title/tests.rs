//! 見せる名前の性質。部品から組み立てた道筋の名前を、組み立てた部品と比べる。

use super::{Refusal, Shown, hidden, shown_name, title_parts};
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop, prop_assert, prop_assert_eq, prop_oneof, proptest};

/// UTF-16 の列。
fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 区切りも `:` も `.` も持たない名前。
fn stem() -> impl Strategy<Value = String> {
    "[a-zA-Z0-9 _*/-]{1,8}"
}

/// 見せる拡張子、見せない拡張子、無し。
fn extension() -> impl Strategy<Value = (String, bool)> {
    prop_oneof![
        Just((String::new(), false)),
        "\\.(txt|exe|x|lnkk|ur)".prop_map(|text| (text, false)),
        prop::sample::select(vec![".lnk", ".LNK", ".Url", ".pif", ".scf", ".library-ms", ".zfsendtotarget", ".accountpicture-ms", ".website"]).prop_map(|text| (text.to_owned(), true)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_name_of_a_built_path(rooted: bool, folders in prop::collection::vec(stem(), 0..3), stem in stem(), (extension, unseen) in extension(), slash: bool) {
        let mut path = units(if rooted { "C:\\" } else { "" });
        for folder in folders {
            path.extend(units(&folder));
            path.extend(units("\\"));
        }
        let from = path.len();
        path.extend(units(&stem));
        path.extend(units(&extension));
        let shown: Vec<u16> = units(&stem).into_iter().chain(units(if unseen { "" } else { &extension })).collect();
        if slash {
            path.extend(units("\\"));
        }
        let parts = title_parts(&path);
        prop_assert!(parts.is_ok());
        if let Ok(parts) = parts {
            prop_assert_eq!(parts.from, from);
            prop_assert_eq!(path.get(parts.shown(&path)).map(<[u16]>::to_vec), Some(shown.clone()));
            prop_assert_eq!(shown_name(&path), Ok(Shown { name: shown, whole: !unseen && !slash }));
        }
    }

    #[test]
    fn a_hidden_extension_alone_is_a_name(path in prop::sample::select(vec![".lnk", ".pif", ".search-ms"])) {
        let path = units(path);
        prop_assert_eq!(title_parts(&path).map(|parts| parts.shown(&path)), Ok(0..path.len()));
    }

    #[test]
    fn trailing_dots_are_dropped_only_from_relative_paths(stem in "[a-z]{1,6}", dots in 1usize..4, starred: bool, rooted: bool) {
        let head = if rooted { "C:\\" } else { "" };
        let star = if starred { "*" } else { "" };
        let path = units(&format!("{head}{stem}{star}{}", ".".repeat(dots)));
        let from = head.len();
        // `*` のすぐ後の `.` は一つ残す。
        let kept = if rooted { path.len() } else { from.saturating_add(stem.len()).saturating_add(star.len().saturating_mul(2)) };
        prop_assert_eq!(title_parts(&path).map(|parts| parts.end), Ok(kept));
    }

    #[test]
    fn long_and_odd_paths_are_refused(rooted: bool, extra in 0usize..6, odd in prop::sample::select(vec![":", "\\\\", "\\..\\", "..."])) {
        let head = if rooted { "C:\\" } else { "" };
        let limit: usize = if rooted { 259 } else { 256 };
        let path = units(&format!("{head}{}", "a".repeat(limit.saturating_add(extra).saturating_sub(head.len()))));
        prop_assert_eq!(title_parts(&path).err(), (extra > 0).then_some(Refusal::LongPath));
        prop_assert_eq!(title_parts(&units(&format!("{head}a{odd}"))).err().is_some(), odd != "...");
    }

    #[test]
    fn hidden_ignores_ascii_case(name in prop::sample::select(vec![".lnk", ".url", ".desklink", ".mydocs"]), upper in any::<u16>()) {
        let mixed: String = name.chars().enumerate().map(|(i, c)| if u32::from(upper) >> (i % 16) & 1 == 1 { c.to_ascii_uppercase() } else { c }).collect();
        prop_assert!(hidden(&units(&mixed)));
    }
}

#[test]
fn a_dot_after_a_leading_star_is_kept() {
    assert_eq!(title_parts(&units("*.")).map(|parts| parts.end), Ok(2));
}
