use sake_winapi::args::Hwnd;

use super::active_word;

/// GetActiveWindow は呼んだスレッドの活性のウィンドウだけを返す。任意のハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn user_active_word() {
    let (hwnd, own): (u32, bool) = (kani::any(), kani::any());
    let word = active_word(Some(Hwnd(hwnd)), own);
    assert_eq!(word, if own { hwnd } else { 0 });
    assert_eq!(active_word(None, own), 0);
}
