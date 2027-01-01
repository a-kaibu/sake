//! 項目の処理の性質。Windows との照合は guest/shellitem.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;
use sake_winfiles::searching::sole::path;

use super::{BHID_SFOBJECT, BHID_STREAM, IID_ISHELLFOLDER, IID_ISTREAM, bind_to_handler, get_attributes, get_display_name, IID_ISHELLITEM, compare, get_parent, sh_create_item_from_parsing_name};
use crate::item::{E_FAIL, S_FALSE, CO_E_NOTINITIALIZED, MK_E_NOOBJECT, S_OK};
use crate::shell::testing::{Alone, OUT, TEXT};

/// IID を置く番地。
const IID: u32 = 0x5000;
/// 問う IID を置く番地。
const WANTED: u32 = 0x5100;

/// 道筋 `text` の項目。
fn item(state: &mut Alone, text: &str) -> ComObject {
    let name = state.put_wide(TEXT, text);
    let iid = state.put(IID, &IID_ISHELLITEM);
    sh_create_item_from_parsing_name(state, (name, Va::new(0), iid, WordOut::narrow(Va::new(OUT)))).unwrap();
    ComObject(state.number(OUT))
}

proptest! {
    #[test]
    fn a_folder_shows_its_name_and_attributes(name in "d[a-z]{1,7}", mask in any::<u32>()) {
        let mut state = Alone::new(Word::Narrow);
        state.tree.place(&path(&[name.as_str(), "file"]));
        let text = format!("C:\\{name}");
        let this = item(&mut state, &text);
        // SIGDN_NORMALDISPLAY、SIGDN_FILESYSPATH、SIGDN_DESKTOPABSOLUTEPARSING。
        for (form, expected) in [(0, &name), (0x8005_8000, &text), (0x8002_8000, &text)] {
            let shown = get_display_name(&mut state, (this, Number(form), WordOut::narrow(Va::new(OUT)))).unwrap();
            prop_assert_eq!(shown.value, S_OK);
            let block = state.number(OUT);
            prop_assert_eq!(&state.wide(block), expected);
        }
        prop_assert_eq!(state.held(), 3);
        let answer = get_attributes(&mut state, (this, Flags(mask), Va::new(OUT))).unwrap();
        let found = state.number(OUT);
        prop_assert_eq!(found & !mask, 0);
        prop_assert_eq!(answer, Answer::new(if found == mask { S_OK } else { S_FALSE }));
        // SFGAO_FOLDER。
        prop_assert_eq!(found & 0x2000_0000, mask & 0x2000_0000);
    }

    #[test]
    fn only_the_measured_handler_is_refused_with_a_result(folder in any::<bool>(), stream in any::<bool>()) {
        let mut state = Alone::new(Word::Narrow);
        state.tree.place(&path(&["dir", "file"]));
        let this = item(&mut state, if folder { "C:\\dir" } else { "C:\\dir\\file" });
        let handler = state.put(IID, if stream { &BHID_STREAM } else { &BHID_SFOBJECT });
        let wanted = state.put(WANTED, if stream { &IID_ISTREAM } else { &IID_ISHELLFOLDER });
        let answer = bind_to_handler(&mut state, (this, Va::new(0), handler, wanted, WordOut::narrow(Va::new(OUT))));
        if folder == stream {
            prop_assert_eq!(answer, Ok(Answer::fail(WinError::SUCCESS, E_FAIL)));
            prop_assert_eq!(state.number(OUT), 0);
        } else {
            prop_assert!(matches!(answer, Err(Halt::Refused(_))));
        }
    }

    #[test]
    fn an_item_knows_its_parent_and_itself(parts in prop::collection::vec("f[a-z]{1,4}", 0..5)) {
        let mut state = Alone::new(Word::Narrow);
        if !parts.is_empty() {
            state.tree.place(&path(&parts));
        }
        let name = state.put_wide(TEXT, &format!("C:\\{}", parts.join("\\")));
        let iid = state.put(IID, &IID_ISHELLITEM);
        let out = Va::new(OUT);
        let made = sh_create_item_from_parsing_name(&mut state, (name, Va::new(0), iid, WordOut::narrow(out)));
        prop_assert_eq!(made, Ok(Answer::fail(WinError::MORE_DATA, S_OK)));
        let mut this = ComObject(state.number(OUT));
        // SICHINT_CANONICAL の自分との比べ。
        prop_assert_eq!(compare(&mut state, (this, this, Flags(0x1000_0000), out)), Ok(Answer::new(S_OK)));
        prop_assert_eq!(state.number(OUT), 0);
        // 根、PC、デスクトップの順に上がって終わる。
        for _ in 0..parts.len().saturating_add(2) {
            prop_assert_eq!(get_parent(&mut state, (this, WordOut::narrow(out))), Ok(Answer::new(S_OK)));
            this = ComObject(state.number(OUT));
        }
        prop_assert_eq!(get_parent(&mut state, (this, WordOut::narrow(out))), Ok(Answer::new(MK_E_NOOBJECT)));
        prop_assert_eq!(state.number(OUT), 0);
    }
}

#[test]
fn no_item_is_made_before_com_starts() {
    let mut state = Alone::new(Word::Narrow);
    state.com = false;
    let answer = sh_create_item_from_parsing_name(&mut state, (Va::new(TEXT), Va::new(0), Va::new(IID), WordOut::narrow(Va::new(OUT))));
    assert_eq!(answer, Ok(Answer::fail(WinError::SUCCESS, CO_E_NOTINITIALIZED)));
    assert!(state.made.is_empty());
}
