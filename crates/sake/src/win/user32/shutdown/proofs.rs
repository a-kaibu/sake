//! 終了を止める理由の答えの Kani の検証。

use super::{Action, answer};
use crate::win::error::WinError;

/// ウィンドウが無ければ 1400、作れば必ず持ち、除けるのは持つときだけ (持たなければ 87)。
#[kani::proof]
#[kani::unwind(2)]
fn user32_shutdown_reason() {
    let held: Option<bool> = kani::any();
    let create: bool = kani::any();
    let got = answer(held, if create { Action::Create } else { Action::Destroy });
    match held {
        None => assert!(got == Err(WinError::INVALID_WINDOW_HANDLE)),
        Some(_) if create => assert!(got == Ok(true)),
        Some(true) => assert!(got == Ok(false)),
        Some(false) => assert!(got == Err(WinError::INVALID_PARAMETER)),
    }
}
