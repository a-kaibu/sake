use proptest::prelude::*;

use super::{Arg, Args};

proptest! {
    #[test]
    fn a_window_call_lists_three_values_and_a_signed_word(words: [u32; 4]) {
        let mut room = [const { Arg::Value(0) }; 4];
        let window = Args::Window(words);
        let listed = window.listed(&mut room);
        let [hwnd, message, wparam, lparam] = words;
        prop_assert_eq!(listed, [Arg::Value(hwnd), Arg::Value(message), Arg::Value(wparam), Arg::Signed(lparam)]);
        let kept = listed.to_vec();
        let mut other = [const { Arg::Value(1) }; 4];
        let again = Args::from(kept.clone());
        prop_assert_eq!(again.listed(&mut other), kept);
    }
}
