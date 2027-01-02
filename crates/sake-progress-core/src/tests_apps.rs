//! 実際のアプリが使う関数の数え方の試験。

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;

use crate::apps::{Groups, Names, covered, documented, names, share_of, used, write_names};
use crate::apps_page::{html, markdown};
use crate::scan::{home, mentioned, preferred, strings, without_exports};

fn table() -> impl Strategy<Value = Names> {
    proptest::collection::btree_map("[a-c]{1,2}", proptest::collection::btree_set("[A-Da-d]{1,3}", 1..4), 0..4)
}

fn one(dll: &str, name: &str) -> Names {
    BTreeMap::from([(dll.to_owned(), BTreeSet::from([name.to_owned()]))])
}

proptest! {
    #[test]
    fn a_written_list_comes_back(table in table()) {
        prop_assert_eq!(names(&write_names("説明", &table)), Ok(table));
    }

    #[test]
    fn used_counts_every_pair_once(apps in proptest::collection::vec(table(), 0..4), ours in table()) {
        let apps: Vec<(String, Names)> = apps.into_iter().enumerate().map(|(index, names)| (index.to_string(), names)).collect();
        let counted = used(&apps, &ours);
        let pairs: usize = apps.iter().flat_map(|(_, names)| names.values()).map(BTreeSet::len).sum();
        let missing: usize = counted.missing.iter().map(|one| one.apps.len()).sum();
        prop_assert_eq!(counted.weighted_of, pairs);
        prop_assert_eq!(counted.weighted_have.saturating_add(missing), pairs);
        prop_assert_eq!(counted.have.saturating_add(counted.missing.len()), counted.of);
        let ordered = counted.missing.is_sorted_by(|a, b| a.apps.len() >= b.apps.len());
        prop_assert!(ordered);
        let share = share_of(&apps, &ours);
        prop_assert_eq!((share.apps, share.have, share.of), (counted.apps, counted.weighted_have, counted.weighted_of));
        let text = markdown(&counted, &Groups { fixed: share, unseen: share });
        prop_assert!(text.contains("実際のアプリが使う関数"));
        prop_assert!(!html(&counted, str::to_owned).is_empty());
    }

    #[test]
    fn covered_stays_within_the_documented(public in table(), ours in table()) {
        let (have, of) = covered(public.keys(), &public, &ours);
        prop_assert!(have <= of);
    }

    #[test]
    fn terminated_names_are_found(name in "[A-Z][a-z]{3,8}") {
        let bytes = format!("\u{1}{name}\0x\0lower\0");
        prop_assert_eq!(strings(bytes.as_bytes()), BTreeSet::from([name.clone()]));
        let dll = name.to_ascii_lowercase();
        let narrow = format!("\u{1}{name}.DLL\0");
        prop_assert!(mentioned(narrow.as_bytes()).contains(&dll));
        let wide: Vec<u8> = name.bytes().flat_map(|byte| [byte, 0]).collect();
        prop_assert!(mentioned(&wide).contains(&dll));
    }

    #[test]
    fn a_preferred_dll_exports_the_name(exports in table(), name in "[A-Da-d]{1,3}") {
        if let Some(dll) = preferred(&name, &exports, |_| true) {
            let has = exports.get(dll).is_some_and(|names| names.contains(&name));
            prop_assert!(has);
        }
        prop_assert_eq!(home("zz", &name, &exports), "zz");
    }
}

proptest! {
    #[test]
    fn only_the_export_directory_is_cleared(bytes in proptest::collection::vec(any::<u8>(), 0..400), wide in any::<bool>()) {
        let mut file = bytes;
        file.resize(400, 7);
        let magic: u16 = if wide { 0x20B } else { 0x10B };
        for (at, part) in [(0x3C, 0x40_u32.to_le_bytes().as_slice()), (0x58, magic.to_le_bytes().as_slice())] {
            for (to, byte) in file.iter_mut().skip(at).zip(part) {
                *to = *byte;
            }
        }
        let copy = without_exports(&file);
        let changed = copy.as_ref().map(|copy| copy.iter().zip(&file).filter(|(a, b)| a != b).count());
        prop_assert!(changed.is_some_and(|count| count <= 8));
        prop_assert_eq!(without_exports(b"MZ"), None);
    }
}

#[test]
fn api_sets_resolve_to_the_exporting_dll() {
    let exports = one("kernel32", "Sleep");
    assert_eq!(home("api-ms-win-core-synch-l1-2-0", "Sleep", &exports), "kernel32");
    assert_eq!(home("api-ms-win-crt-heap-l1-1-0", "malloc", &exports), "ucrtbase");
}

#[test]
fn declarations_give_the_exported_name() {
    let source = "windows_link::link!(\"ADVAPI32.dll\" \"system\" \"SystemFunction036\" fn RtlGenRandom(a : u32) -> bool);\n\
                  windows_link::link!(\"kernel32.dll\" \"system\" fn Beep(a : u32) -> bool);\n";
    let mut found = Names::new();
    documented(source, &mut found);
    let mut expected = one("advapi32", "SystemFunction036");
    expected.extend(one("kernel32", "Beep"));
    assert_eq!(found, expected);
}
