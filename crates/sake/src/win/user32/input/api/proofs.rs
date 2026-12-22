//! 隠れた枠つきのウィンドウを見せる形 (`framed_show`) の性質。Windows 実機との照合は guest/showframed.c・guest/showplain.c・
//! guest/showpopcap.c の縦断試験。

use super::{ActiveNow, FramedCall, FramedShow, SW_SHOW, SW_SHOWDEFAULT, framed_call, framed_show};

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

/// 全ての見え方・形・活性・表示の指定で: 何も送らないのは見えるウィンドウへの SW_SHOW と見える大きさ 0 のポップアップへの SW_RESTORE
/// だけ、前面に見せるのは活性の無いときの隠れた大きさのあるポップアップと WM_SIZE をまだ送っていないメニューの行の無いウィンドウへの
/// SW_SHOW だけ、後ろに見せるのは活性の無いときの測った三つの形への SW_SHOWDEFAULT と隠れた大きさ 0 のポップアップへの SW_SHOW だけ、
/// 活性化を送らずに見せるのはもう活性の測った形への二つの指定だけで、他の指定は止まる。
#[kani::proof]
#[kani::unwind(1)]
fn user_framed_call() {
    let (visible, command): (bool, u32) = kani::any();
    let shape = framed_show(kani::any(), kani::any(), kani::any());
    let active = match kani::any::<u8>() % 3 {
        0 => ActiveNow::Nobody,
        1 => ActiveNow::This,
        _ => ActiveNow::Other,
    };
    let nobody = active == ActiveNow::Nobody;
    let measured = matches!(shape, FramedShow::MenuBar | FramedShow::EmptyPopup | FramedShow::WithoutMenuBar);
    let front = matches!(shape, FramedShow::PopupWithArea | FramedShow::WithoutMenuBar);
    let empty = shape == FramedShow::EmptyPopup;
    let call = framed_call(visible, shape, active, command);
    assert_eq!(call == Ok(FramedCall::Already), visible && (command == SW_SHOW || empty && command == SW_RESTORE));
    assert_eq!(call == Ok(FramedCall::Front), !visible && nobody && front && command == SW_SHOW);
    assert_eq!(call == Ok(FramedCall::Behind), !visible && nobody && (measured && command == SW_SHOWDEFAULT || empty && command == SW_SHOW));
    assert_eq!(
        call == Ok(FramedCall::Kept),
        !visible && active == ActiveNow::This && shape == FramedShow::WithoutMenuBar && (command == SW_SHOW || command == SW_SHOWDEFAULT),
    );
}

use super::{FramedCall, FramedShow, SW_RESTORE, SW_SHOW, SW_SHOWDEFAULT, framed_call, framed_show};
