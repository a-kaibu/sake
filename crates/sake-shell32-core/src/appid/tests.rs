//! 決めた ID が読み返せること。

use proptest::prelude::*;
use sake_winapi::args::FromArg as _;
use sake_winapi::portable::WordOut;
use sake_winapi::step::Answer;
use sake_winapi::word::Word;

use super::{E_FAIL, E_INVALIDARG, S_OK, get_app_user_model_id, set_app_user_model_id};
use crate::shell::testing::{Alone, OUT, TEXT};

proptest! {
    #[test]
    fn prop_a_set_id_reads_back(id in "[a-zA-Z0-9. ]{0,140}") {
        let mut alone = Alone::new(Word::Narrow);
        let at = alone.put_wide(TEXT, &id);
        let set = set_app_user_model_id(&mut alone, (at,)).expect("止まらない");
        let got = get_app_user_model_id(&mut alone, (WordOut::from_arg(OUT),)).expect("止まらない");
        prop_assert_eq!(set, Answer::new(if id.len() <= 127 { S_OK } else { E_INVALIDARG }));
        if id.is_empty() || id.len() > 127 {
            prop_assert_eq!(got, Answer::new(E_FAIL));
            prop_assert_eq!(alone.number(OUT), 0);
        } else {
            prop_assert_eq!(got, Answer::new(S_OK));
            let place = alone.number(OUT);
            prop_assert_eq!(alone.wide(place), id);
        }
    }
}
