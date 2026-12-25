//! UI の状態の語の Kani の検証。

use super::{Change, HIDE_ALL, SHOW_ALL, UIS_INITIALIZE, changes, word};

#[kani::proof]
#[kani::unwind(1)]
fn user_ui_state_word() {
    let hidden: bool = kani::any();
    assert_eq!(word(hidden), u32::from(hidden) * 3);
}

#[kani::proof]
#[kani::unwind(1)]
fn user_ui_state_change() {
    let (wparam, hidden, keyboard): (u32, bool, bool) = (kani::any(), kani::any(), kani::any());
    let after = match wparam {
        3 => Some(!keyboard),
        0x0003_0001 => Some(true),
        0x0003_0002 => Some(false),
        0x0001_0002 if !hidden => Some(false),
        _ => None,
    };
    assert_eq!((UIS_INITIALIZE, HIDE_ALL, SHOW_ALL), (3, 0x0003_0001, 0x0003_0002));
    assert_eq!(changes(wparam, hidden, keyboard), after.map(|after| if after == hidden { Change::Same } else { Change::To(if after { HIDE_ALL } else { SHOW_ALL }) }));
}
