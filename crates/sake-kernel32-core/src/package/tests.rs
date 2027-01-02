//! パッケージの名前の関数の性質。

use proptest::prelude::*;
use sake_winapi::args::Number;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::current_package;

proptest! {
    #[test]
    fn a_desktop_process_has_no_package(length in any::<u32>(), buffer in any::<u32>()) {
        let expected = if length == 0 { 87 } else { 15_700 };
        prop_assert_eq!(current_package((), (Va::new(length), Number(buffer))), Ok(Answer::new(expected)));
    }
}
