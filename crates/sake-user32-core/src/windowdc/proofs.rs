//! 画面の DC のウィンドウの証明。

use super::screen_window;

/// GetDC・ReleaseDC で画面の DC を指すのは NULL とデスクトップのウィンドウだけ。任意のハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn user_screen_window() {
    let hwnd: u32 = kani::any();
    assert_eq!(screen_window(hwnd), hwnd == 0 || hwnd == 0x0001_000C);
}
