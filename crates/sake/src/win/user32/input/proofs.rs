//! 入力の宛先の規則。

use crate::win::user32::Hwnd;

/// GetActiveWindow は呼んだスレッドの活性のウィンドウだけを返す。任意のハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn user_active_word() {
    let (hwnd, own): (u32, bool) = (kani::any(), kani::any());
    let word = super::api::active_word(Some(Hwnd(hwnd)), own);
    assert_eq!(word, if own { hwnd } else { 0 });
    assert_eq!(super::api::active_word(None, own), 0);
}

/// 任意の捕まえたウィンドウと点の下のウィンドウで、宛先が Windows 実機の規則 (guest/capture.golden) の通りで、見える子の上だけを断ること。
#[kani::proof]
#[kani::unwind(1)]
fn user_mouse_aim() {
    let (captured, inside, held, child): (bool, bool, bool, bool) = kani::any();
    let (owner, front) = (Hwnd(kani::any()), Hwnd(kani::any()));
    let found = super::aim(captured.then_some(owner), inside.then_some(front), held, child);
    let refused = !captured && inside && child;
    assert_eq!(found.is_err(), refused);
    if let Ok(target) = found {
        let owned = captured && (inside || held);
        assert_eq!(target.is_some(), owned || !captured && inside);
        assert!(target.is_none_or(|(hwnd, mark)| mark == owned && hwnd == if owned { owner } else { front }));
    }
}
