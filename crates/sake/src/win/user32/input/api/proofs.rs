//! 隠れた枠つきのウィンドウを見せる形 (`framed_show`) の性質。Windows 実機との照合は guest/showframed.c・guest/showplain.c・
//! guest/showpopcap.c の縦断試験。

use super::{Bring, FramedCall, FramedShow, SW_RESTORE, SW_SHOW, SW_SHOWDEFAULT, bring_case, framed_call, framed_show};
use crate::win::user32::Hwnd;


/// 測った三つの形 (まだ送っていないウィンドウと、メニューの行の無い送った大きさ 0 のポップアップ) だけを見せ、他の全ての組は
/// 測っていない形になる。
#[kani::proof]
#[kani::unwind(1)]
fn user_framed_show() {
    let menu: bool = kani::any();
    let pending: bool = kani::any();
    let empty: bool = kani::any();
    let shown = matches!(framed_show(menu, pending, empty), FramedShow::MenuBar | FramedShow::EmptyPopup | FramedShow::WithoutMenuBar);
    assert_eq!(shown, pending || (!menu && empty));
    assert_eq!(framed_show(menu, pending, empty) == FramedShow::WithoutMenuBar, !menu && pending);
    assert_eq!(framed_show(menu, pending, empty) == FramedShow::MenuBar, menu && pending);
}

/// 全ての見え方・形・表示の指定で: 何も送らないのは見えるウィンドウへの SW_SHOW と見える大きさ 0 のポップアップへの SW_RESTORE だけ、
/// 前面に見せるのは隠れた大きさのあるポップアップと WM_SIZE をまだ送っていないメニューの行の無いウィンドウへの SW_SHOW だけ、
/// 後ろに見せるのは測った三つの形への SW_SHOWDEFAULT と隠れた大きさ 0 のポップアップへの SW_SHOW だけで、他の指定は止まる。
#[kani::proof]
#[kani::unwind(1)]
fn user_framed_call() {
    let (visible, command): (bool, u32) = kani::any();
    let shape = framed_show(kani::any(), kani::any(), kani::any());
    let measured = matches!(shape, FramedShow::MenuBar | FramedShow::EmptyPopup | FramedShow::WithoutMenuBar);
    let front = matches!(shape, FramedShow::PopupWithArea | FramedShow::WithoutMenuBar);
    let call = framed_call(visible, shape, command);
    assert_eq!(call == Ok(FramedCall::Already), visible && (command == SW_SHOW || shape == FramedShow::EmptyPopup && command == SW_RESTORE));
    assert_eq!(call == Ok(FramedCall::Front), !visible && front && command == SW_SHOW);
    assert_eq!(call == Ok(FramedCall::Behind), !visible && (measured && command == SW_SHOWDEFAULT || shape == FramedShow::EmptyPopup && command == SW_SHOW));
}

/// 全ての状態で: 見えてフォーカスがあり活性のウィンドウがあるときだけ受け、何も送らないのは自分が活性で前面のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_foreground_bring() {
    let (visible, focused, behind, some): (bool, bool, bool, bool) = kani::any();
    let (active, hwnd): (u32, u32) = kani::any();
    let answer = bring_case(visible, focused, behind, some.then_some(Hwnd(active)), Hwnd(hwnd));
    assert_eq!(answer.is_ok(), visible && focused && some);
    if let Ok(bring) = answer {
        assert_eq!(bring == Bring::Activate, active != hwnd);
        assert_eq!(bring == Bring::Already, active == hwnd && !behind);
    }
}

/// GetActiveWindow は呼んだスレッドの活性のウィンドウだけを返す。任意のハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn user_active_word() {
    let (hwnd, own): (u32, bool) = (kani::any(), kani::any());
    let word = super::active_word(Some(crate::win::user32::Hwnd(hwnd)), own);
    assert_eq!(word, if own { hwnd } else { 0 });
    assert_eq!(super::active_word(None, own), 0);
}
