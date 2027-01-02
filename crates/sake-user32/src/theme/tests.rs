use proptest::prelude::*;
use sake::win::callback::Arg;

use super::{rewritten, widened};

proptest! {
    #[test]
    fn only_the_listed_messages_are_rewritten(message: u32, wparam: u32, lparam: u32) {
        let args = vec![Arg::Value(1), Arg::Value(message), Arg::Value(wparam), Arg::Signed(lparam)];
        if !rewritten(message) {
            prop_assert_eq!(widened(message, args.clone()), args);
        }
    }
}
