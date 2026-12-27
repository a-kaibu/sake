//! 隠れた枠つきのウィンドウを見せる形 (`framed_show`) の性質。Windows 実機との照合は guest/showframed.c・guest/showplain.c・
//! guest/showpopcap.c の縦断試験。

use super::{Framed, FramedCall, FramedShow, SW_RESTORE, SW_SHOW, SW_SHOWDEFAULT, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, framed_call, framed_show};

/// 測った三つの形 (まだ送っていないウィンドウと、メニューの行の無い送った大きさ 0 のポップアップ) だけを見せ、他の全ての組は
/// 測っていない形になる。
#[kani::proof]
#[kani::unwind(1)]
fn user_framed_show() {
    let menu: bool = kani::any();
    let pending: bool = kani::any();
    let empty: bool = kani::any();
    let shown = matches!(framed_show(Framed { menu, size_pending: pending, empty }), FramedShow::MenuBar | FramedShow::EmptyPopup | FramedShow::WithoutMenuBar);
    assert_eq!(shown, pending || (!menu && empty));
    assert_eq!(framed_show(Framed { menu, size_pending: pending, empty }) == FramedShow::WithoutMenuBar, !menu && pending);
    assert_eq!(framed_show(Framed { menu, size_pending: pending, empty }) == FramedShow::MenuBar, menu && pending);
}

/// 全ての見え方・形・表示の指定で: 何も送らないのは見えるウィンドウへの SW_SHOW と見える大きさ 0 のポップアップへの SW_RESTORE と大きさのあるメニューの行の無い見えるウィンドウへの SW_SHOWNORMAL と SW_RESTORE と SW_SHOWDEFAULT と WM_SIZE をまだ送っていないメニューの行の無い見えるウィンドウへの SW_SHOWDEFAULT と、大きさのあるメニューの行の無い見えるウィンドウへの SW_SHOWNOACTIVATE だけ、
/// 前面に見せるのは隠れた大きさのあるポップアップと WM_SIZE をまだ送っていないメニューの行の無いウィンドウへの SW_SHOW と、後のウィンドウへの SW_SHOWNORMAL だけ、
/// 後ろに見せるのは測った三つの形への SW_SHOWDEFAULT と隠れた大きさ 0 のポップアップへの SW_SHOW だけで、他の指定は止まる。
#[kani::proof]
#[kani::unwind(1)]
fn user_framed_call() {
    let (visible, command): (bool, u32) = kani::any();
    let shape = framed_show(Framed { menu: kani::any(), size_pending: kani::any(), empty: kani::any() });
    let measured = matches!(shape, FramedShow::MenuBar | FramedShow::EmptyPopup | FramedShow::WithoutMenuBar);
    let front = matches!(shape, FramedShow::PopupWithArea | FramedShow::WithoutMenuBar);
    let call = framed_call(visible, shape, command);
    assert_eq!(call == Ok(FramedCall::Already), visible && (command == SW_SHOW || shape == FramedShow::EmptyPopup && command == SW_RESTORE || shape == FramedShow::PopupWithArea && (command == SW_SHOWNORMAL || command == SW_RESTORE || command == SW_SHOWDEFAULT) || shape == FramedShow::WithoutMenuBar && command == SW_SHOWDEFAULT || front && command == SW_SHOWNOACTIVATE));
    assert_eq!(call == Ok(FramedCall::Front), !visible && (front && command == SW_SHOW || shape == FramedShow::WithoutMenuBar && command == SW_SHOWNORMAL));
    assert_eq!(call == Ok(FramedCall::Behind), !visible && (measured && command == SW_SHOWDEFAULT || shape == FramedShow::EmptyPopup && command == SW_SHOW));
}

/// GetActiveWindow は呼んだスレッドの活性のウィンドウだけを返す。任意のハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn user_active_word() {
    let (hwnd, own): (u32, bool) = (kani::any(), kani::any());
    let word = crate::input::focus::active_word(Some(sake::win::args::Hwnd(hwnd)), own);
    assert_eq!(word, if own { hwnd } else { 0 });
    assert_eq!(crate::input::focus::active_word(None, own), 0);
}
