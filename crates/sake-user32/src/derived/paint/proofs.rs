//! NM_CUSTOMDRAW の状態の Kani の検証。

use super::item_state;

#[kani::proof]
#[kani::unwind(1)]
fn user_themed_button_state() {
    let (focused, hidden): (bool, bool) = (kani::any(), kani::any());
    let state = item_state(focused, hidden);
    assert_eq!(state & 0x10 != 0, focused);
    assert_eq!(state & 0x200 != 0, !hidden);
    assert_eq!(state & !0x210, 0);
}
