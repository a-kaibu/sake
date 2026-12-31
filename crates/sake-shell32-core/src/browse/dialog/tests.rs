use proptest::prelude::*;

use super::path::{parts_of, same_name};

#[test]
fn a_path_splits_into_its_names() {
    let names = |texts: &[&str]| texts.iter().map(|text| text.encode_utf16().collect()).collect::<Vec<Vec<u16>>>();
    assert_eq!(parts_of(b"C:\\a\\b c"), Some(names(&["a", "b c"])));
    assert_eq!(parts_of(b"c:\\a\\"), Some(names(&["a"])));
    assert_eq!(parts_of(b"C:\\"), Some(Vec::new()));
    assert_eq!(parts_of(b"D:\\a"), None);
    assert_eq!(parts_of(b"a\\b"), None);
}

proptest! {
    #[test]
    fn a_drive_path_splits_into_what_it_joins(names in proptest::collection::vec("[a-zA-Z0-9 ._]{1,8}", 0..4)) {
        let path = format!("C:\\{}", names.join("\\"));
        let expected: Vec<Vec<u16>> = names.iter().map(|name| name.encode_utf16().collect()).collect();
        prop_assert_eq!(parts_of(path.as_bytes()), Some(expected));
    }

    #[test]
    fn names_compare_without_case(name in "[a-zA-Z0-9 ._-]{0,12}") {
        let units: Vec<u16> = name.encode_utf16().collect();
        let upper: Vec<u16> = name.to_ascii_uppercase().encode_utf16().collect();
        prop_assert!(same_name(&units, &upper));
        let mut longer = units.clone();
        longer.push(u16::from(b'x'));
        prop_assert!(!same_name(&units, &longer));
    }
}
