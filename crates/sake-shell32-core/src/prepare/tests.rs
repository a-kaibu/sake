//! 書く前の道筋の用意の性質。Windows との照合は guest/pathwrite.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::args::{Flags, FromArg, Hwnd, TextIn};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;
use sake_winfiles::searching::sole::path;

use super::{PATH_NOT_FOUND, S_OK, sh_path_prepare_for_write_a};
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
        for (index, there) in asked.into_iter().enumerate() {
            let answer = prepare(&mut state, if there { b"C:\\here\0" } else { b"C:\\gone\0" });
            let missing = if index == 0 { WinError::SUCCESS } else { WinError::PATH_NOT_FOUND };
            prop_assert_eq!(answer, Ok(if there { Answer::fail(WinError::INVALID_PARAMETER, S_OK) } else { Answer::fail(missing, PATH_NOT_FOUND) }));
        }
        prop_assert!(state.tree.kind(&path(&["gone"]).folded()).is_none());
        prop_assert!(matches!(prepare(&mut state, b"C:\\here\\file\0"), Err(Halt::Refused(_))));
    }
}
