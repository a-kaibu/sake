//! 手続きの答えをそのまま返すメッセージの証明。

use super::direct_result;

/// 手続きの答えをそのまま返すのは WM_CTLCOLOR* と五つのメッセージだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_direct_results() {
    let message: u32 = kani::any();
    let colour = 0x0132 <= message && message <= 0x0138;
    let named = message == 0x0039 || message == 0x002E || message == 0x002F || message == 0x0037 || message == 0x0110;
    let expected = colour || named;
    assert_eq!(direct_result(message), expected);
}
