//! WINNLSEnableIME の送り先 (`switch`) の性質。

use crate::win::cases::User32Case;

/// WINNLSEnableIME は、指したウィンドウか、NULL ならフォーカスのあるウィンドウへだけ送る。任意の引数の形とフォーカスと状態。
#[kani::proof]
#[kani::unwind(1)]
fn user_ime_switch() {
    use crate::win::user32::Hwnd;
    use crate::win::user32::ime::{Named, Switch, switch};
    let window = Hwnd(kani::any());
    let named = match kani::any::<u8>() % 4 {
        0 => Named::Null,
        1 => Named::Missing,
        2 => Named::Own(window),
        _ => Named::Foreign,
    };
    let focus = if kani::any() { Some(Hwnd(kani::any())) } else { None };
    let windows: bool = kani::any();
    match switch(named, focus, windows) {
        Ok(Switch::Announce(target)) => assert!(named == Named::Own(target) || (named == Named::Null && focus == Some(target))),
        Ok(Switch::Untouched) => assert!(named == Named::Null && focus.is_none() && !windows),
        Ok(Switch::Silent) => assert!(windows && (named == Named::Missing || (named == Named::Null && focus.is_none()))),
        Err(User32Case::ImeWindowlessThread) => assert!(named == Named::Missing && !windows),
        Err(User32Case::ImeOtherThreadsWindow) => assert!(named == Named::Foreign),
        Err(_) => unreachable!(),
    }
}
