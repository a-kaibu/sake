use proptest::prelude::*;
use sake_winapi::args::Hwnd;

use super::*;

proptest! {
    #[test]
    fn only_the_western_page_answers(hwnd in any::<u32>(), japanese in any::<bool>()) {
        let page = if japanese { CodePage::Japanese } else { CodePage::Western };
        let answer = winnls_get_enable_status(page, (Hwnd(hwnd),));
        if japanese {
            prop_assert!(matches!(answer, Err(Halt::Refused(_))));
        } else {
            prop_assert_eq!(answer, Ok(Answer::fail(WinError::CALL_NOT_IMPLEMENTED, FALSE)));
        }
    }
}
