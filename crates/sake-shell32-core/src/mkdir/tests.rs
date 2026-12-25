//! 作るディレクトリの列の性質。

use proptest::prelude::*;

use super::{relative, steps};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 区切り・点・ドライブが混ざる名前。
fn name() -> impl Strategy<Value = Vec<u16>> {
    let part = prop_oneof![Just(""), Just("."), Just(".."), Just("a"), Just("b c"), Just("d/e"), Just("...")];
    (prop_oneof![Just("C:"), Just(""), Just("D:sf")], prop::collection::vec(part, 0..6))
        .prop_map(|(head, parts)| units(&std::iter::once(head).chain(parts).collect::<Vec<_>>().join("\\")))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 作る名前はどれも名前の始まりで、区切りで終わらず、長くなる順に並ぶ。
    #[test]
    fn steps_are_growing_prefixes(name in name()) {
        let all = steps(&name);
        for step in &all {
            prop_assert!(name.starts_with(step) && step.last() != Some(&u16::from(b'\\')));
        }
        for pair in all.windows(2) {
            prop_assert!(pair[1].starts_with(pair[0]) && pair[1].len() > pair[0].len());
        }
    }

    /// 最後に作る名前は、終わりの区切りを除いた全体。
    #[test]
    fn the_last_step_is_the_whole_name(name in name()) {
        let mut whole = name.as_slice();
        while let Some(rest) = whole.strip_suffix(&[u16::from(b'\\')]) {
            whole = rest;
        }
        let drive_or_root = whole.is_empty() || (whole.len() == 2 && whole.ends_with(&[u16::from(b':')]));
        prop_assert_eq!(steps(&name).last().copied(), (!drive_or_root).then_some(whole));
    }

    /// 区切りかドライブで始まる名前だけが完全。
    #[test]
    fn only_separators_and_drives_start_full_names(first in any::<u16>(), second in any::<u16>()) {
        let full = first == u16::from(b'\\') || first == u16::from(b'/') || (first != 0 && second == u16::from(b':'));
        prop_assert_eq!(relative(first, second), !full);
    }
}

/// guest/shmkdir.golden の名前の形。
#[test]
fn measured_names() {
    let made = |name: &str| steps(&units(name)).into_iter().map(<[u16]>::to_vec).collect::<Vec<_>>();
    assert_eq!(made(r"C:\sf\trail\"), [units(r"C:\sf"), units(r"C:\sf\trail")]);
    assert_eq!(made(r"C:\sf\a/b"), [units(r"C:\sf"), units(r"C:\sf\a/b")]);
    assert_eq!(made(r"C:\sf\m\..\n"), [units(r"C:\sf"), units(r"C:\sf\m"), units(r"C:\sf\m\.."), units(r"C:\sf\m\..\n")]);
    assert_eq!(made(r"C:\a\\b"), [units(r"C:\a"), units(r"C:\a\\b")]);
    assert_eq!(made(r"\sf"), [units(r"\sf")]);
    assert_eq!(made(r"C:\"), Vec::<Vec<u16>>::new());
}
