//! 書く前の道筋の用意の性質。Windows との照合は guest/pathwrite.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::args::{Flags, FromArg, Hwnd, TextIn};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::word::Word;
use sake_winfiles::searching::sole::path;

use super::{Form, NOT_DIRECTORY, PATH_NOT_FOUND, S_OK, form, sh_path_prepare_for_write_a, without_file_name};
use crate::shell::testing::{Alone, TEXT};

proptest! {
    #[test]
    fn only_the_first_missing_path_has_no_error(asked in prop::collection::vec(any::<bool>(), 1..6)) {
        let mut state = Alone::new(Word::Narrow);
        state.tree.place(&path(&["here", "file"]));
        let prepare = |state: &mut Alone, name: &[u8]| {
            state.put(TEXT, name);
            sh_path_prepare_for_write_a(state, (Hwnd(0), Va::new(0), TextIn::from_arg(TEXT), Flags(0)))
        };
        let mut seen_missing = false;
        for there in asked {
            let answer = prepare(&mut state, if there { b"C:\\here\0" } else { b"C:\\gone\0" });
            let missing = if seen_missing { WinError::PATH_NOT_FOUND } else { WinError::SUCCESS };
            seen_missing |= !there;
            prop_assert_eq!(answer, Ok(if there { Answer::fail(WinError::INVALID_PARAMETER, S_OK) } else { Answer::fail(missing, PATH_NOT_FOUND) }));
        }
        prop_assert!(state.tree.kind(&path(&["gone"]).folded()).is_none());
        prop_assert_eq!(prepare(&mut state, b"C:\\here\\file\0"), Ok(Answer::fail(WinError::DIRECTORY, NOT_DIRECTORY)));
    }

    #[test]
    fn prop_the_file_name_is_removed(parts in prop::collection::vec("[a-z]{1,4}", 0..4), leaf in "[a-z.]{0,4}") {
        let folder = format!("C:\\{}", parts.join("\\"));
        let name: Vec<u16> = format!("{}{}{leaf}", folder, if parts.is_empty() { "" } else { "\\" }).encode_utf16().collect();
        let stripped = without_file_name(&name);
        prop_assert!(name.starts_with(stripped));
        let expected: Vec<u16> = folder.encode_utf16().collect();
        prop_assert_eq!(stripped, expected.as_slice());
        prop_assert_eq!(form(stripped), Some(Form::Rooted));
        let alone: Vec<u16> = leaf.encode_utf16().collect();
        prop_assert!(without_file_name(&alone).is_empty());
    }
}
