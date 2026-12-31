//! 表のウィンドウのハンドルが [`super::DESKTOP`] にならないこと (`next_window_handle`) の全ての入力についての性質。

/// 渡すハンドルはデスクトップでなく、次の覚えはそれより大きい。
#[kani::proof]
#[kani::unwind(1)]
fn user_desktop_handles() {
    let next: u32 = kani::any();
    if let Some((hwnd, after)) = super::next_window_handle(next) {
        assert_ne!(hwnd, super::DESKTOP);
        assert!(after > hwnd);
    }
}
