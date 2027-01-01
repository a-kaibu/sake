//! DC の描く先の証明。

use sake_winapi::args::Hwnd;

use super::DcAim;

/// WindowFromDC の答え: ウィンドウの DC はその値、画面の DC はデスクトップ (0x1000C)、メモリの DC と NULL は 0、他は止める。
#[kani::proof]
#[kani::unwind(1)]
fn user_drawn_window() {
    let (hwnd, kind): (u32, u8) = kani::any();
    let (aim, expected) = match kind {
        0 => (DcAim::Window(Hwnd(hwnd)), Some(hwnd)),
        1 => (DcAim::Nothing, Some(0)),
        2 => (DcAim::Screen, Some(0x0001_000C)),
        _ => (DcAim::Other, None),
    };
    assert!(aim.shown() == expected);
}
