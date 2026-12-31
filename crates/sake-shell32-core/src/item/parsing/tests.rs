//! 道筋から ITEMIDLIST を作る処理の性質。Windows との照合は guest/parsename.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::Answer;
use sake_winapi::word::Word;
use sake_winfiles::searching::sole::path;

use super::{il_create_from_path_w, sh_parse_display_name};
use crate::item::{E_FILE_NOT_FOUND, S_OK};
use crate::itemlist::calls::sh_get_path_from_id_list_w;
use crate::shell::testing::{Alone, OUT, TEXT};

proptest! {
    #[test]
    fn a_parsed_name_reads_back_as_its_path(parts in prop::collection::vec("f[a-z]{1,4}", 1..5), placed in any::<bool>()) {
        let mut state = Alone::new(Word::Narrow);
        let text = format!("C:\\{}", parts.join("\\"));
        if placed {
            state.tree.place(&path(&parts));
        }
        let name = state.put_wide(TEXT, &text);
        let out = WordOut::narrow(Va::new(OUT));
        let parsed = sh_parse_display_name(&mut state, (name, Va::new(0), out, Number(0), Va::new(0))).unwrap();
        prop_assert_eq!(parsed.value, if placed { S_OK } else { E_FILE_NOT_FOUND });
        let list = state.number(OUT);
        let name = state.put_wide(TEXT, &text);
        let created = il_create_from_path_w(&mut state, (name,)).unwrap().value;
        prop_assert_eq!((list != 0, created != 0), (placed, placed));
        prop_assert_eq!(state.held(), if placed { 2 } else { 0 });
        if placed {
            for list in [list, created] {
                prop_assert_eq!(sh_get_path_from_id_list_w(&mut state, (Va::new(list), Va::new(TEXT))), Ok(Answer::fail(WinError::SUCCESS, 1)));
                prop_assert_eq!(state.wide(TEXT), text.clone());
            }
        }
    }
}
