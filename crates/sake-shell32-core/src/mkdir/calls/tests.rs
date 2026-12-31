//! 途中ごとディレクトリを作る関数の性質。Windows との照合は guest/shmkdir.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::SecurityIn;
use sake_winapi::step::Answer;
use sake_winapi::word::Word;
use sake_winfiles::searching::sole::path;
use sake_winfiles::volume::Kind;

use super::{sh_create_directory, sh_create_directory_ex_a};
use crate::cases::Shell32Case;
use crate::shell::refused;
use crate::shell::testing::{Alone, TEXT};

const fn told(error: WinError) -> Answer {
    Answer::fail(error, error.number())
}

proptest! {
    #[test]
    fn every_directory_of_the_path_is_made(parts in prop::collection::vec("d[a-z]{1,3}", 1..5), blocked in any::<prop::sample::Index>()) {
        let name = format!("C:\\{}", parts.join("\\"));
        let mut state = Alone::new(Word::Narrow);
        let at = state.put_wide(TEXT, &name);
        prop_assert_eq!(sh_create_directory(&mut state, (Hwnd(0), at)), Ok(told(WinError::SUCCESS)));
        prop_assert_eq!(state.tree.kind(&path(&parts).folded()), Some(Kind::Directory));
        prop_assert_eq!(sh_create_directory(&mut state, (Hwnd(0), at)), Ok(told(WinError::ALREADY_EXISTS)));
        // 途中がファイルなら、その下は作れない。
        let mut state = Alone::new(Word::Narrow);
        let depth = blocked.index(parts.len()).saturating_add(1);
        state.tree.place(&path(parts.get(..depth).unwrap()));
        let at = state.put(TEXT, format!("{name}\0").as_bytes());
        let answer = sh_create_directory_ex_a(&mut state, (Hwnd(0), at, SecurityIn::narrow(Va::new(0)))).unwrap();
        prop_assert_eq!(answer.error, Some(if depth == parts.len() { WinError::ALREADY_EXISTS } else { WinError::PATH_NOT_FOUND }));
        prop_assert_eq!(state.tree.kind(&path(&parts).folded()).is_some(), depth == parts.len());
    }

    #[test]
    fn a_relative_name_makes_nothing(name in "[a-z]{0,8}", owner in any::<bool>()) {
        let mut state = Alone::new(Word::Narrow);
        let at = state.put_wide(TEXT, &name);
        let answer = sh_create_directory(&mut state, (Hwnd(u32::from(owner)), at));
        let expected = if owner { Err(refused(Shell32Case::OwnedFailure)) } else { Ok(told(WinError::BAD_PATHNAME)) };
        prop_assert_eq!(answer, expected);
        prop_assert_eq!(state.tree.kind(&path(&[name.as_str()]).folded()).is_some(), false);
    }
}
