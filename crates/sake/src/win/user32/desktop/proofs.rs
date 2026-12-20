//! デスクトップのウィンドウの GetWindowLongA の値 (`desktop_long`) と、表のウィンドウのハンドルが [`super::DESKTOP`]
//! にならないこと (`next_window_handle`) の全ての入力についての性質。Windows 実機との照合は guest/desktopwin.c の縦断試験。

/// GWL_STYLE と GWL_EXSTYLE だけを答え、他の全ての番号は測っていない。
#[kani::proof]
#[kani::unwind(1)]
fn user_desktop_longs() {
    let index: u32 = kani::any();
    match super::desktop_long(index) {
        Some(value) => {
            assert!(index == 0xFFFF_FFF0 || index == 0xFFFF_FFEC);
            assert_eq!(value, if index == 0xFFFF_FFF0 { 0x9600_0000 } else { 0 });
        }
        None => assert!(index != 0xFFFF_FFF0 && index != 0xFFFF_FFEC),
    }
    let next: u32 = kani::any();
    if let Some((hwnd, after)) = crate::win::user32::next_window_handle(next) {
        assert_ne!(hwnd, super::DESKTOP);
        assert!(after > hwnd);
    }
}
