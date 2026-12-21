//! WS_VISIBLE で作るウィンドウの見せ方の Kani の検証。

use super::{Active, Shown, shown};

/// フォーカスがあり活性が無く前面を取れないなら前面にせずに、フォーカスがあり他のプロセスの前面でないウィンドウが活性で
/// 前面を取れるなら前面にして見せ、他の組は全て拒む。WM_NCACTIVATE の wParam は前面にするときだけ 1。
#[kani::proof]
#[kani::unwind(2)]
fn user32_shown() {
    let focused: bool = kani::any();
    let foreground: bool = kani::any();
    let which: u8 = kani::any();
    let active = match which % 3 {
        0 => Active::None,
        1 => Active::OtherBehind,
        _ => Active::Other,
    };
    let got = shown(focused, active, foreground);
    if focused && active == Active::None && !foreground {
        assert!(got == Some(Shown::Behind));
    } else if focused && active == Active::OtherBehind && foreground {
        assert!(got == Some(Shown::Foreground));
    } else {
        assert!(got.is_none());
    }
    assert!(Shown::Behind.nc_active() == 0 && Shown::Foreground.nc_active() == 1);
}
