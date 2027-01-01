use proptest::prelude::*;

use super::types::TYPES;
use super::{Extension, display_name, is_root, split, type_name};

#[test]
fn the_table_is_sorted_for_searching() {
    assert!(TYPES.windows(2).all(|pair| pair[0].0 < pair[1].0));
}

proptest! {
    #[test]
    fn prop_names_split_by_backslash_and_extension(dir in "[a-z/.]{0,6}", stem in "[a-z ]{1,6}", extension in "[a-z]{1,4}", dots in 0usize..3, drive in "[a-zA-Z]") {
        let name = format!("{dir}\\{stem}.{extension}{}", ".".repeat(dots));
        let leaf = format!("{stem}.{extension}");
        prop_assert_eq!(split(name.as_bytes()), Some((leaf.as_bytes(), Some(extension.as_bytes()))));
        prop_assert_eq!(split(stem.as_bytes()), Some((stem.as_bytes(), None)));
        let nothing = format!("{dir}\\{}", ".".repeat(dots));
        prop_assert_eq!(split(nothing.as_bytes()), None);
        for root in [format!("{drive}:"), format!("{drive}:\\")] {
            prop_assert!(is_root(root.as_bytes()));
        }
        prop_assert!(!is_root(name.as_bytes()));
    }

    #[test]
    fn prop_unlisted_types_name_their_extension(extension in "q[a-z0-9]{1,5}", stem in "[a-z]{1,6}", at in any::<prop::sample::Index>()) {
        // `q` で始まる拡張子にも表にある型がある (.qds)。
        prop_assume!(TYPES.iter().all(|(listed, ..)| !listed.eq_ignore_ascii_case(&extension)));
        let expected = format!("{} File", extension.to_ascii_uppercase());
        prop_assert_eq!(type_name(Some(extension.as_bytes())), Some(expected.into_bytes()));
        prop_assert_eq!(type_name(None), Some(b"File".to_vec()));
        let leaf = format!("{stem}.{extension}");
        prop_assert_eq!(display_name(leaf.as_bytes(), Some(extension.as_bytes())), Some(leaf.as_bytes()));
        let (known, name, hidden) = TYPES[at.index(TYPES.len())];
        let upper = known.to_ascii_uppercase();
        prop_assert_eq!(type_name(Some(upper.as_bytes())), Some(name.as_bytes().to_vec()));
        let leaf = format!("{stem}.{upper}");
        let shown = if hidden == Extension::Hidden { stem.as_bytes() } else { leaf.as_bytes() };
        prop_assert_eq!(display_name(leaf.as_bytes(), Some(upper.as_bytes())), Some(shown));
    }
}
