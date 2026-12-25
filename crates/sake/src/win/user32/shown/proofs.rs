//! WS_VISIBLE で作るウィンドウの見せ方の Kani の検証。

use super::{Active, shown_behind};

/// フォーカスがあり、活性のウィンドウが無いか他のプロセスの前面でないものなら見せ、他の組は全て拒む。
#[kani::proof]
#[kani::unwind(2)]
fn user32_shown() {
    let focused: bool = kani::any();
    let which: u8 = kani::any();
    let active = match which % 3 {
        0 => Active::None,
        1 => Active::OtherBehind,
        _ => Active::Other,
    };
    assert!(shown_behind(focused, active) == (focused && active != Active::Other));
}
