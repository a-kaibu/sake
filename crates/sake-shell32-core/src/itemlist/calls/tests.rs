//! ITEMIDLIST を扱う関数の性質。Windows との照合は guest/shpaths.c・guest/shlocs.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::args::{Csidl, Flags, Handle, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::Answer;
use sake_winapi::word::Word;

use super::{E_INVALIDARG, il_free, sh_get_folder_location, sh_get_path_from_id_list_a, sh_get_path_from_id_list_w, sh_get_special_folder_location};
use crate::folders::Folder;
use crate::folders::standing::{Place, place};
use crate::shell::testing::{Alone, OUT, TEXT};

proptest! {
    #[test]
    fn the_two_ways_locate_the_same(number in 0_u32..0x100, reserved in 0_u32..2) {
        let out = WordOut::narrow(Va::new(OUT));
        let (mut one, mut other) = (Alone::new(Word::Narrow), Alone::new(Word::Narrow));
        let special = sh_get_special_folder_location(&mut one, (Hwnd(0), Csidl(number), out));
        let folder = sh_get_folder_location(&mut other, (Hwnd(0), Csidl(number), Handle(0), Flags(reserved), out));
        prop_assert_eq!(folder, special);
        prop_assert_eq!((other.number(OUT), other.held()), (one.number(OUT), one.held()));
        prop_assert!(sh_get_folder_location(&mut other, (Hwnd(0), Csidl(number), Handle(1), Flags(reserved), out)).is_err());
    }

    #[test]
    fn a_located_folder_reads_back_and_is_freed(number in 0_u32..0x100) {
        let mut state = Alone::new(Word::Narrow);
        let out = WordOut::narrow(Va::new(OUT));
        let expected = match place(number) {
            Some(Place::Folder(folder)) => folder.path(Word::Narrow),
            Some(Place::Virtual(_) | Place::Drives | Place::Network) => String::new(),
            Some(Place::Unknown) => {
                prop_assert_eq!(sh_get_special_folder_location(&mut state, (Hwnd(0), Csidl(number), out)), Ok(Answer::new(E_INVALIDARG)));
                prop_assert_eq!((state.number(OUT), state.held()), (0, 0));
                return Ok(());
            }
            None => return Ok(()),
        };
        let located = sh_get_special_folder_location(&mut state, (Hwnd(0), Csidl(number), out)).unwrap();
        prop_assert_eq!(located.value, 0);
        let list = Va::new(state.number(OUT));
        let found = Answer::fail(WinError::SUCCESS, u32::from(!expected.is_empty()));
        prop_assert_eq!(sh_get_path_from_id_list_a(&mut state, (list, Va::new(TEXT))), Ok(found));
        // 一覧の綴り (System32) と道筋の綴り (system32) は、大文字と小文字だけが違う。
        prop_assert!(state.narrow(TEXT).eq_ignore_ascii_case(&expected));
        prop_assert_eq!(sh_get_path_from_id_list_w(&mut state, (list, Va::new(TEXT))), Ok(found));
        prop_assert!(state.wide(TEXT).eq_ignore_ascii_case(&expected));
        prop_assert_eq!(il_free(&mut state, (list,)), Ok(Answer::new(0)));
        prop_assert_eq!(state.held(), 0);
        prop_assert!(il_free(&mut state, (list,)).is_err());
    }
}

#[test]
fn no_list_empties_the_buffer() {
    let mut state = Alone::new(Word::Narrow);
    assert_eq!(sh_get_path_from_id_list_a(&mut state, (Va::new(0), Va::new(OUT))), Ok(Answer::new(0)));
    assert_eq!(state.narrow(OUT), "");
    assert_eq!(Folder::of_csidl(0), Some(Folder::Desktop));
}
