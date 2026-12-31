//! 項目の名前を記憶域で引く性質。Windows との照合は guest/shellitem.c・guest/parsename.c の縦断試験。

use proptest::prelude::*;
use sake_text::Wtf8;
use sake_winapi::error::WinError;
use sake_winapi::word::Word;
use sake_winfiles::searching::sole::path;

use super::{Sought, entries, seek};
use crate::item::Item;
use crate::shell::testing::{Alone, TEXT};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

proptest! {
    #[test]
    fn a_placed_file_is_found_in_any_case(parts in prop::collection::vec("f[a-z]{1,4}", 1..5), missing in any::<prop::sample::Index>()) {
        let mut state = Alone::new(Word::Narrow);
        state.tree.place(&path(&parts));
        let text = format!("C:\\{}", parts.join("\\"));
        let name = state.put_wide(TEXT, &text.to_ascii_uppercase());
        prop_assert_eq!(seek(&mut state, name), Ok(Sought::Found(Item::Node(parts.iter().map(|part| units(part)).collect()))));
        // ファイルの下は誤った名前。
        let name = state.put_wide(TEXT, &format!("{text}\\x"));
        prop_assert_eq!(seek(&mut state, name), Ok(Sought::Malformed(WinError::MORE_DATA)));
        // 一つを無い名前に替えると、それが最後でなければ途中が無い。
        let at = missing.index(parts.len());
        let mut other = parts.clone();
        *other.get_mut(at).unwrap() = String::from("gone");
        let name = state.put_wide(TEXT, &format!("C:\\{}", other.join("\\")));
        prop_assert_eq!(seek(&mut state, name), Ok(Sought::Missing { nested: at.saturating_add(1) != parts.len() }));
    }

    #[test]
    fn a_folder_lists_what_was_placed(files in prop::collection::btree_set("f[a-z]{1,4}", 0..5), folders in prop::collection::btree_set("d[a-z]{1,4}", 0..5)) {
        let mut state = Alone::new(Word::Narrow);
        state.tree.place(&path(&["top", "one"]));
        for name in &files {
            state.tree.place(&path(&["top", name.as_str()]));
        }
        for name in &folders {
            state.tree.place(&path(&["top", name.as_str(), "in", "file"]));
        }
        let mut listed = Vec::new();
        for entry in entries(&mut state, &[units("TOP")]).unwrap() {
            prop_assert_eq!(entry.folder, entry.subfolders);
            prop_assert!(!entry.hidden && !entry.system);
            listed.push((String::from(Wtf8::from_units(&entry.name).as_str().unwrap()), entry.folder));
        }
        listed.sort();
        let mut expected: Vec<(String, bool)> = files.into_iter().chain([String::from("one")]).map(|name| (name, false)).collect();
        expected.extend(folders.into_iter().map(|name| (name, true)));
        expected.sort();
        prop_assert_eq!(listed, expected);
        prop_assert!(entries(&mut state, &[units("top"), units("one")]).is_err());
    }
}
