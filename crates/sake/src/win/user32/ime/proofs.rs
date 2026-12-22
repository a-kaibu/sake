//! WINNLSEnableIME の送り先 (`switch`) の性質。

use crate::win::cases::User32Case;

/// WINNLSEnableIME は、指したウィンドウか、NULL ならフォーカスのあるウィンドウへだけ送る。任意のハンドルとフォーカスと状態。
#[kani::proof]
#[kani::unwind(1)]
fn user_ime_switch() {
    use crate::win::user32::ime::{Switch, switch};
    let hwnd: u32 = kani::any();
    let focus = if kani::any() { Some(crate::win::user32::Hwnd(kani::any())) } else { None };
    let windows: bool = kani::any();
    match switch(hwnd, focus, windows) {
        Ok(Switch::Announce(target)) => assert!(focus == Some(target) && (hwnd == 0 || hwnd == target.0)),
        Ok(Switch::Untouched) => assert!(hwnd == 0 && focus.is_none() && !windows),
        Err(User32Case::ImeUnfocusedThread) => assert!(hwnd == 0 && focus.is_none() && windows),
        Err(User32Case::ImeUnfocusedWindow) => assert!(hwnd != 0 && focus.is_none_or(|focus| focus.0 != hwnd)),
        Err(_) => unreachable!(),
    }
}
