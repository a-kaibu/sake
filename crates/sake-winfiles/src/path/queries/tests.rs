//! ファイルの名前の読み方の性質。

use proptest::prelude::*;
use sake_host::HostPath;
use sake_kernel32_core::codepage::CodePage;
use sake_text::{Wide, Wtf8};

use super::{Search, absent_device, answer_units, current_name, current_units, encode_name, encode_units, ntfs_order, resolve_wide, search, search_units, terminated};
use crate::path::PathError;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn folder(name: &str) -> HostPath {
    HostPath::new(vec![Wtf8::from(name)])
}

proptest! {
    #[test]
    fn only_the_listed_devices_are_absent(name in "[A-Z]{1,8}") {
        let listed = ["SICE", "NTICE", "SIWVID", "SIWDEBUG", "ICEEXT", "DBXSTAND", "EXSTAND", "TRW", "FILEVXD", "FILEMON", "REGVXD", "REGMON"];
        let asked = format!("\\\\.\\{name}");
        prop_assert_eq!(absent_device(asked.as_bytes()), listed.contains(&name.as_str()));
        prop_assert!(!absent_device(name.as_bytes()));
    }

    #[test]
    fn ascii_names_are_encoded_as_their_bytes(name in "[ -~]{0,32}", western in any::<bool>()) {
        let page = if western { CodePage::Western } else { CodePage::Japanese };
        let asked = units(&name);
        prop_assert_eq!(encode_units(&asked, page), Ok(name.as_bytes().to_vec()));
        prop_assert_eq!(answer_units(&asked, page), Ok(name.as_bytes().to_vec()));
        prop_assert_eq!(encode_name(&Wtf8::from(name.as_str()), page), Ok(name.as_bytes().to_vec()));
    }

    #[test]
    fn a_surrogate_is_not_a_932_name(low in 0xDC00_u16..0xDFFF) {
        let refused = encode_units(&[low], CodePage::Japanese);
        prop_assert!(matches!(refused, Err(PathError::Unsupported(_))));
    }

    #[test]
    fn the_current_directory_is_under_the_drive(name in "d[a-z]{0,7}") {
        let current = folder(&name);
        let expected = format!("C:\\{name}");
        prop_assert_eq!(current_units(&current), units(&expected));
        prop_assert_eq!(current_name(&current, CodePage::Western), Ok(expected.into_bytes()));
    }

    #[test]
    fn a_search_splits_the_folder_and_the_pattern(dir in "d[a-z]{0,7}", stem in "d[a-z]{0,7}") {
        let current = folder("base");
        let asked = format!("C:\\{dir}\\{stem}*");
        let found = search_units(&units(&asked), &current);
        let pattern = format!("{stem}*");
        prop_assert_eq!(found, Ok(Search { dir: folder(&dir), pattern: Wtf8::from(pattern.as_str()) }));
        let empty = search_units(&[], &current);
        prop_assert!(empty.is_err());
    }

    #[test]
    fn an_over_long_name_is_refused(length in 300_usize..400) {
        let name = vec![b'a'; length];
        let refused = search(&name, sake_kernel32_core::files::names::NamePage::ansi(CodePage::Western), &folder("base"));
        prop_assert!(matches!(refused, Err(PathError::Unsupported(_))));
    }

    #[test]
    fn a_wide_name_resolves_like_its_units(stem in "d[a-z]{0,7}") {
        let current = folder("base");
        let found = resolve_wide(&Wide::new(units(&stem)), &current);
        prop_assert_eq!(found, Ok(HostPath::new(vec![Wtf8::from("base"), Wtf8::from(stem.as_str())])));
        let empty = resolve_wide(&Wide::new(Vec::new()), &current);
        prop_assert!(empty.is_err());
    }

    #[test]
    fn terminated_names_end_with_one_zero_unit(name in "\\PC{0,16}") {
        let asked = units(&name);
        let bytes = terminated(&asked);
        prop_assert_eq!(bytes.len(), asked.len().saturating_add(1).saturating_mul(2));
        prop_assert!(bytes.ends_with(&[0, 0]));
        prop_assert_eq!(ntfs_order(&Wtf8::from(name.as_str())).len(), asked.len());
    }
}
