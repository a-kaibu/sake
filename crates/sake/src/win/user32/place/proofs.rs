//! SetWindowPos の SWP_HIDEWINDOW の形の Kani の検証。

use super::{Hiding, hide_case};
use crate::win::cases::User32Case;

/// 子の無いトップレベルだけを隠し、見えるものは前面でない活性のときだけ、隠れたものはいつでも受ける。
#[kani::proof]
#[kani::unwind(2)]
fn user_hide_case() {
    let lone_top: bool = kani::any();
    let visible: bool = kani::any();
    let active_behind: bool = kani::any();
    let got = hide_case(lone_top, visible, active_behind);
    if !lone_top || (visible && !active_behind) {
        assert!(got == Err(User32Case::HideUnmeasured));
    } else if visible {
        assert!(got == Ok(Hiding::Shown));
    } else {
        assert!(got == Ok(Hiding::Hidden));
    }
}

/// IsIconic: 任意の様式で、WS_MINIMIZE (0x20000000) のあるときだけ TRUE。
#[kani::proof]
#[kani::unwind(1)]
fn user_iconic_answer() {
    let style: u32 = kani::any();
    assert_eq!(super::iconic_answer(style), (style >> 29) & 1);
}
