//! 作るディレクトリの列の性質。

use proptest::prelude::*;

use super::{canonical, relative, steps};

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

    /// 畳んだ名前をもう一度畳んでも変わらない。
    #[test]
    fn canonical_names_stay(name in name()) {
        let once = canonical(&name);
        prop_assert_eq!(canonical(&once), once);
    }

    /// 畳んだ名前に `.` の部分は無く、`..` は残らない (ドライブか根の後では消える)。
    #[test]
    fn canonical_names_have_no_dot_parts(name in name()) {
        let once = canonical(&name);
        for part in once.split(|unit| *unit == u16::from(b'\\')) {
            prop_assert!(part != units(".") && part != units(".."));
        }
    }

    /// 作る名前はどれも名前の始まりで、長くなる順に並び、最後は全体。
    #[test]
    fn steps_grow_towards_the_whole_name(name in name()) {
        let name = canonical(&name);
        let all: Vec<&[u16]> = steps(&name);
        for pair in all.windows(2) {
            prop_assert!(pair[1].starts_with(pair[0]) && pair[1].len() > pair[0].len());
        }
        if let Some(last) = all.last() {
            prop_assert_eq!(*last, name.as_slice());
        }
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
    let made = |name: &str| steps(&canonical(&units(name))).into_iter().map(<[u16]>::to_vec).collect::<Vec<_>>();
    assert_eq!(made(r"C:\sf\dots\..\up"), [units(r"C:\sf"), units(r"C:\sf\up")]);
    assert_eq!(made(r"C:\sf\trail\"), [units(r"C:\sf"), units(r"C:\sf\trail")]);
    assert_eq!(made(r"C:\sf\a/b"), [units(r"C:\sf"), units(r"C:\sf\a/b")]);
    assert_eq!(made(r"C:\sf\m\..\n\o"), [units(r"C:\sf"), units(r"C:\sf\n"), units(r"C:\sf\n\o")]);
    assert_eq!(made(r"\sf"), [units(r"\sf")]);
    assert_eq!(made(r"C:\"), Vec::<Vec<u16>>::new());
}
