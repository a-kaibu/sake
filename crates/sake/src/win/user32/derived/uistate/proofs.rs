//! UI の状態の語の Kani の検証。

use super::{HIDE_ALL, UIS_INITIALIZE, changes, word};

#[kani::proof]
#[kani::unwind(1)]
fn user_ui_state_word() {
    let hidden: bool = kani::any();
    assert_eq!(word(hidden), u32::from(hidden) * 3);
}

#[kani::proof]
#[kani::unwind(1)]
fn user_ui_state_change() {
    let (wparam, hidden): (u32, bool) = (kani::any(), kani::any());
    let measured = wparam == UIS_INITIALIZE || wparam == HIDE_ALL;
    assert_eq!(changes(wparam, hidden), measured.then_some(!hidden));
}
