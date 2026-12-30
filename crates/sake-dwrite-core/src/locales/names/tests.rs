use proptest::prelude::*;

use super::{Found, NATIVE, Names, native};
use crate::locales::{shaped, tagged};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 受けた名前は、どちらの区切りでも覚える。受けない名前と、短くした名前の元は覚えない。
#[test]
fn an_accepted_name_is_remembered_with_either_joint() {
    let mut names = Names::default();
    let mut ask = |name: &str| names.find(&units(name), |key| key == units("ja-jp"));
    assert_eq!(ask("ja_JP"), Found::Exact);
    assert_eq!(ask("qa_bb"), Found::Unknown);
    assert_eq!(ask("QA-bb"), Found::Exact);
    assert_eq!(ask("qa_bb"), Found::Exact);
    assert_eq!(ask("qb-bb-bbbbbbbbb"), Found::Shortened);
    assert_eq!(ask("qb_bb"), Found::Exact);
    assert_eq!(ask("qb_bb_b"), Found::Unknown);
    assert_eq!(ask("-aa"), Found::Unknown);
    assert_eq!(ask("qc-b"), Found::Shortened);
    assert_eq!(ask("qc_b"), Found::Unknown);
}

/// 長さの上限は NLS だけにある。
#[test]
fn only_nls_limits_the_length() {
    let name = |length: usize| -> Vec<u16> { units(&"x_".repeat(64)).into_iter().take(length).collect() };
    assert!(shaped(&name(83)) && !shaped(&name(85)));
    assert!(tagged(&name(83)) && tagged(&name(85)) && !tagged(&name(84)));
}

/// 言語の後は `-` か終わりだけ。
#[test]
fn native_digits_follow_the_language() {
    for name in ["en", "EN-us", "hi-Latn-IN", "mn-MONG", "mn-Mong-CN", "pa-xx"] {
        assert!(native(&units(name)), "{name}");
    }
    for name in ["", "e", "eng", "en_US", "mn", "mn-Cyrl", "ja-JP", "enx"] {
        assert!(!native(&units(name)), "{name}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_found_name_is_found_again(name in "[a-zA-Z_-]{0,12}") {
        let mut names = Names::default();
        let name = units(&name);
        let first = names.find(&name, |_| false);
        if first == Found::Exact {
            prop_assert_eq!(names.find(&name, |_| false), Found::Exact);
        }
    }

    #[test]
    fn a_native_language_may_be_followed_by_a_hyphen(at in any::<prop::sample::Index>(), rest in "[a-z]{0,4}", upper: bool) {
        let language = at.get(&NATIVE);
        let language = if upper { language.to_ascii_uppercase() } else { (*language).to_owned() };
        prop_assert!(native(&units(&language)));
        let followed = units(&format!("{language}-{rest}"));
        prop_assert!(native(&followed));
    }
}
