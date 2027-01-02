use super::{ChildShow, Framed, FramedCall, FramedShow, PlainShow, SW_RESTORE, SW_SHOW, SW_SHOWDEFAULT, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, child_show, framed_call, framed_show, plain_show};
use crate::setforeground::Visibility;

fn visibility() -> Visibility {
    if kani::any() { Visibility::Visible } else { Visibility::Hidden }
}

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
    let seen = visibility();
    let visible = seen == Visibility::Visible;
    let command: u32 = kani::any();
    let shape = framed_show(Framed { menu: kani::any(), size_pending: kani::any(), empty: kani::any() });
    let measured = matches!(shape, FramedShow::MenuBar | FramedShow::EmptyPopup | FramedShow::WithoutMenuBar);
    let front = matches!(shape, FramedShow::PopupWithArea | FramedShow::WithoutMenuBar);
    let call = framed_call(seen, shape, command);
    assert_eq!(call == Ok(FramedCall::Already), visible && (command == SW_SHOW || shape == FramedShow::EmptyPopup && command == SW_RESTORE || shape == FramedShow::PopupWithArea && (command == SW_SHOWNORMAL || command == SW_RESTORE || command == SW_SHOWDEFAULT) || shape == FramedShow::WithoutMenuBar && command == SW_SHOWDEFAULT || front && command == SW_SHOWNOACTIVATE));
    assert_eq!(call == Ok(FramedCall::Front), !visible && (front && command == SW_SHOW || (shape == FramedShow::WithoutMenuBar || shape == FramedShow::MenuBar) && command == SW_SHOWNORMAL));
    assert_eq!(call == Ok(FramedCall::Behind), !visible && (measured && command == SW_SHOWDEFAULT || shape == FramedShow::EmptyPopup && command == SW_SHOW));
}

/// 子と枠の無いウィンドウ: 何も送らないのは見えるウィンドウだけで、見せるのは隠れたウィンドウだけ、隠すのは SW_HIDE の子だけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_and_plain_show() {
    let seen = visibility();
    let command: u32 = kani::any();
    match child_show(seen, command) {
        Ok(ChildShow::Already) => assert!(seen == Visibility::Visible && command != 0),
        Ok(ChildShow::Hide) => assert!(seen == Visibility::Visible && command == 0),
        Ok(ChildShow::Show) => assert!(seen == Visibility::Hidden && command != 0),
        Err(_) => {}
    }
    match plain_show(seen, command) {
        Ok(PlainShow::Already) => assert!(seen == Visibility::Visible && command == SW_SHOW),
        Ok(PlainShow::Activate) => assert!(seen == Visibility::Hidden),
        Err(_) => {}
    }
}
