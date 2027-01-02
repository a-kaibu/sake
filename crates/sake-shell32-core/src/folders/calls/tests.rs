//! フォルダーの道筋を返す関数の性質。Windows との照合は guest/folderw.c・guest/shpaths.c・guest/knownfolders.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::encoding::Encoding;
use sake_winapi::args::{Bool32, Csidl, Flags, Handle, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;
use sake_winfiles::searching::sole::path;
use sake_winfiles::volume::Kind;

use crate::folders::flags::CREATE;
use super::{UNKNOWN_ID, NOT_FOUND, is_user_an_admin, sh_get_known_folder_path, E_FAIL, E_INVALIDARG, FALSE, FolderPath, SpecialPath, TRUE, folder_path, special_path};
use crate::folders::Folder;
use crate::folders::standing::{Place, place};
use crate::shell::testing::{Alone, OUT, TEXT};

/// 32 ビットと 64 ビットの幅。
fn words() -> impl Strategy<Value = Word> {
    prop::sample::select(vec![Word::Narrow, Word::Wide])
}

/// 文字の形。
fn forms() -> impl Strategy<Value = Encoding> {
    prop::sample::select(vec![Encoding::Ansi, Encoding::Wide])
}

/// 書かれた道筋。
fn written(state: &mut Alone, chars: Encoding) -> String {
    match chars {
        Encoding::Ansi => state.narrow(OUT),
        Encoding::Wide => state.wide(OUT),
    }
}

/// 二つの関数で番号を尋ねる引数。
const fn asked(csidl: u32) -> (FolderPath, SpecialPath) {
    let (owner, buffer) = (Hwnd(0), Va::new(OUT));
    ((owner, Csidl(csidl), Handle(0), Flags(0), buffer), (owner, buffer, Csidl(csidl), Bool32(0)))
}

proptest! {
    #[test]
    fn only_an_elevated_process_is_an_admin(elevated in any::<bool>()) {
        let mut state = Alone::new(Word::Narrow);
        state.tree.elevated = elevated;
        prop_assert_eq!(is_user_an_admin(&mut state, ()), Ok(Answer::new(if elevated { TRUE } else { FALSE })));
    }

    #[test]
    fn a_folder_id_gives_its_path_in_a_block(known in any::<bool>(), create in any::<bool>()) {
        // FOLDERID_Documents。
        let id = if known { [0xFDD3_9AD0, 0x46AF_238F, 0x856C_B4AD, 0xC769_0348] } else { UNKNOWN_ID };
        let mut state = Alone::new(Word::Narrow);
        let at = state.put(TEXT, &id.map(u32::to_le_bytes).concat());
        let flags = Flags(if create { CREATE } else { 0 });
        let answer = sh_get_known_folder_path(&mut state, (at, flags, Handle(0), WordOut::narrow(Va::new(OUT)))).unwrap();
        let block = state.number(OUT);
        prop_assert_eq!(state.held(), usize::from(known));
        if known {
            prop_assert_eq!(answer.value, 0);
            prop_assert_eq!(state.wide(block), Folder::Documents.path(Word::Narrow));
        } else {
            prop_assert_eq!((answer, block), (Answer::fail(WinError::SUCCESS, NOT_FOUND), 0));
        }
    }

    #[test]
    fn a_known_folder_is_written_and_made(number in 0_u32..0x100, create in any::<bool>(), word in words(), chars in forms()) {
        let Some(folder) = Folder::of_csidl(number) else { return Ok(()) };
        let (args, special) = asked(if create { number | CREATE } else { number });
        let mut state = Alone::new(word);
        let answer = folder_path(&mut state, chars, args).unwrap();
        prop_assert_eq!(answer.value, 0);
        prop_assert_eq!(answer.error == Some(WinError::ALREADY_EXISTS), create);
        prop_assert_eq!(written(&mut state, chars), folder.path(word));
        prop_assert_eq!(state.tree.kind(&path(folder.parts(word)).folded()), Some(Kind::Directory));
        // 二つ目の問い合わせは、作る指定でなければ ERROR_NO_TOKEN。
        let again = special_path(&mut state, chars, special).unwrap();
        let error = if create { WinError::ALREADY_EXISTS } else { WinError::NO_TOKEN };
        prop_assert_eq!(again, Answer::fail(error, TRUE));
    }

    #[test]
    fn a_number_without_a_path_leaves_the_buffer(number in 0_u32..0x100, chars in forms()) {
        let mut state = Alone::new(Word::Narrow);
        let before = state.number(OUT);
        let (args, special) = asked(number);
        let (path, special) = (folder_path(&mut state, chars, args), special_path(&mut state, chars, special));
        match place(number) {
            Some(Place::Folder(_)) => return Ok(()),
            Some(Place::Unknown) => prop_assert_eq!((path, special), (Ok(Answer::new(E_INVALIDARG)), Ok(Answer::new(FALSE)))),
            Some(Place::Drives) => prop_assert_eq!((path, special), (Ok(Answer::fail(WinError::SUCCESS, E_FAIL)), Ok(Answer::fail(WinError::SUCCESS, FALSE)))),
            Some(Place::Virtual(_)) => {
                prop_assert_eq!(path, Ok(Answer::fail(WinError::SUCCESS, E_FAIL)));
                prop_assert!(matches!(special, Err(Halt::Refused(_))));
            }
            Some(Place::Network) | None => prop_assert!(matches!((path, special), (Err(Halt::Refused(_)), Err(Halt::Refused(_))))),
        }
        prop_assert_eq!(state.number(OUT), before);
    }

    #[test]
    fn every_number_has_one_place(number in 0_u32..0x100) {
        let found = place(number);
        prop_assert_eq!(Folder::of_csidl(number).map(Place::Folder), found.filter(|place| matches!(place, Place::Folder(_))));
        prop_assert_eq!(Folder::virtual_items(number).map(Place::Virtual), found.filter(|place| matches!(place, Place::Virtual(_))));
    }
}
