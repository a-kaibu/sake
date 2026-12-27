//! WS_DISABLED の証明。

use super::{WS_DISABLED, disabled, enabled};

/// 止めると足し、動かすと外し、他のビットは変えない。IsWindowEnabled はその逆。
#[kani::proof]
#[kani::unwind(1)]
fn user_window_disabled_style() {
    let style: u32 = kani::any();
    let off: bool = kani::any();
    let got = disabled(style, off);
    assert_eq!(got & !WS_DISABLED, style & !WS_DISABLED);
    assert_eq!(got & WS_DISABLED != 0, off);
    assert_eq!(enabled(got), !off);
}
