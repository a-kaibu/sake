//! オブジェクトの参照の性質。Windows との照合は guest/shellitem.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::Answer;
use sake_winapi::word::Word;

use super::{IID_IUNKNOWN, add_ref, open, query_interface, release};
use crate::item::Item;
use crate::item::calls::Items;
use crate::shell::testing::{Alone, OUT, TEXT};

proptest! {
    #[test]
    fn references_balance(asked in prop::collection::vec(any::<bool>(), 0..12)) {
        let mut state = Alone::new(Word::Narrow);
        let object = open::<Items>(&mut state, Item::Drive).unwrap();
        let iid = state.put(TEXT, &IID_IUNKNOWN);
        let mut held = 1_u32;
        for query in asked {
            held = held.saturating_add(1);
            if query {
                prop_assert_eq!(query_interface::<Items>(&mut state, (ComObject(object), iid, WordOut::narrow(Va::new(OUT)))), Ok(Answer::new(0)));
                // IUnknown のポインタはいつも同じで、そこからも同じオブジェクトに着く。
                let unknown = state.number(OUT);
                prop_assert_ne!(unknown, object);
                prop_assert_eq!(query_interface::<Items>(&mut state, (ComObject(unknown), iid, WordOut::narrow(Va::new(OUT)))), Ok(Answer::new(0)));
                prop_assert_eq!(state.number(OUT), unknown);
                prop_assert_eq!(release::<Items>(&mut state, (ComObject(unknown),)), Ok(Answer::new(held)));
            } else {
                prop_assert_eq!(add_ref::<Items>(&mut state, (ComObject(object),)), Ok(Answer::new(held)));
            }
        }
        while held != 0 {
            held = held.saturating_sub(1);
            prop_assert_eq!(release::<Items>(&mut state, (ComObject(object),)), Ok(Answer::new(held)));
        }
        prop_assert!(state.made.is_empty());
        prop_assert!(release::<Items>(&mut state, (ComObject(object),)).is_err());
    }
}
