use proptest::prelude::*;

use super::{Asked, Folder, Lookups, Shown, Told};

/// 番号のあるフォルダーと LocalLow。
fn folders() -> impl Strategy<Value = Folder> {
    (0..64u32).prop_map(|number| Folder::of_csidl(number).unwrap_or(Folder::LocalLow))
}

proptest! {
    #[test]
    fn paths_start_at_the_root_and_hold_every_part(folder in folders()) {
        let path = folder.path();
        let joined = format!("C:\\{}", folder.parts().join("\\"));
        prop_assert_eq!(path, joined);
        let same_names = folder.listed().iter().zip(folder.parts()).all(|(listed, part)| listed.eq_ignore_ascii_case(part));
        prop_assert!(same_names && folder.listed().len() == folder.parts().len());
    }

    #[test]
    fn only_the_first_current_question_succeeds(folder in folders(), other in folders(), names in any::<bool>()) {
        let mut lookups = Lookups::default();
        if names {
            lookups.names_compared();
        }
        lookups.after(folder, Asked::Current);
        prop_assert_eq!(lookups.after(folder, Asked::Current), Told::NoToken);
        prop_assert_eq!(lookups.after(other, Asked::Create), Told::AlreadyExists);
        lookups.shown(Shown::Localized);
        prop_assert_eq!(lookups.after(other, Asked::Current), Told::NoToken);
    }

    #[test]
    fn unknown_ids_have_no_folder(first in 0..0x1000u32, rest in any::<[u32; 3]>()) {
        prop_assert_eq!(Folder::of_id([first, rest[0], rest[1], rest[2]]), None);
    }
}
