//! 名前のコードページの切り替えの性質。

use proptest::prelude::*;
use sake_winapi::step::Answer;

use super::{are_file_apis_ansi, set_file_apis_to_ansi, set_file_apis_to_oem};
use crate::files::names::NameKind;

proptest! {
    #[test]
    fn the_answer_follows_the_last_choice(choices in proptest::collection::vec(any::<bool>(), 1..8)) {
        let mut kind = NameKind::default();
        for ansi in &choices {
            let chosen = if *ansi { set_file_apis_to_ansi(&mut kind, ()) } else { set_file_apis_to_oem(&mut kind, ()) };
            prop_assert_eq!(chosen, Ok(Answer::new(1)));
            prop_assert_eq!(are_file_apis_ansi(&mut kind, ()), Ok(Answer::new(u32::from(*ansi))));
        }
    }
}
