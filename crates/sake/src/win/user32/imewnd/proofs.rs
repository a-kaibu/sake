//! 既定の IME のウィンドウへ送ったメッセージのする操作 (`control`) の、全ての値についての性質。Windows 実機との照合は
//! guest/immwnd.c と guest/imewnd.c の縦断試験。

use super::{StatusWindow, control};

/// 操作になるメッセージは、lParam が 0 の WM_IME_CONTROL の状態の窓の開け閉めの二つだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_ime_window() {
    let [message, command, lparam]: [u32; 3] = kani::any();
    let sent = message == 0x283 && lparam == 0;
    let got = control(message, command, lparam);
    assert_eq!(got == Some(StatusWindow::Close), sent && command == 0x21);
    assert_eq!(got == Some(StatusWindow::Open), sent && command == 0x22);
}
