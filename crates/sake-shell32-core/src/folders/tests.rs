use proptest::prelude::*;
use sake_winapi::word::Word;

use super::{Asked, Folder, Lookups, Shown, Told};

/// 番号のあるフォルダーと、番号の無い LocalLow と保存したゲームとダウンロード。
fn folders() -> impl Strategy<Value = Folder> {
    prop_oneof![Just(Folder::LocalLow), Just(Folder::SavedGames), Just(Folder::Downloads), (0..64u32).prop_map(|number| Folder::of_csidl(number).unwrap_or(Folder::LocalLow))]
}

proptest! {
    #[test]
    fn paths_start_at_the_root_and_hold_every_part(folder in folders(), wide in any::<bool>()) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let path = folder.path(word);
        let joined = format!("C:\\{}", folder.parts(word).join("\\"));
        prop_assert_eq!(path, joined);
        let same_names = folder.listed(word).iter().zip(folder.parts(word)).all(|(listed, part)| listed.eq_ignore_ascii_case(part));
        prop_assert!(same_names && folder.listed(word).len() == folder.parts(word).len());
    }

    /// 番地の幅で変わるのは、このプロセスのビット数の Program Files と Common Files だけ。
    #[test]
    fn only_the_native_program_folders_depend_on_the_width(folder in folders()) {
        let native = matches!(folder, Folder::ProgramFiles | Folder::CommonFiles);
        prop_assert_eq!(folder.path(Word::Wide) != folder.path(Word::Narrow), native);
    }

    #[test]
    fn only_the_first_current_question_succeeds(folder in folders(), other in folders(), names in any::<bool>()) {
        prop_assert!(!folder.nested() || Lookups::default().after(folder, Asked::Current) == Told::NoToken);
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
    fn only_startup_differs_by_default(folder in folders(), wide in any::<bool>()) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let (current, default) = (folder.path(word), folder.default_path(word));
        prop_assert!(current.eq_ignore_ascii_case(&default));
        prop_assert_eq!(current != default, matches!(folder, Folder::Startup | Folder::CommonStartup));
    }

    #[test]
    fn an_item_list_marks_documents(folder in folders()) {
        let mut lookups = Lookups::default();
        lookups.listed();
        let expected = if folder.group() == Folder::Documents.group() || folder.nested() { Told::NoToken } else { Told::Success };
        prop_assert_eq!(lookups.after(folder, Asked::Current), expected);
    }

    #[test]
    fn virtual_folders_have_no_path(number in any::<u32>()) {
        prop_assert!(Folder::virtual_items(number).is_none() || Folder::of_csidl(number).is_none());
    }

    #[test]
    fn unknown_ids_have_no_folder(first in 0..0x1000u32, rest in any::<[u32; 3]>()) {
        prop_assert_eq!(Folder::of_id([first, rest[0], rest[1], rest[2]]), None);
    }
}
