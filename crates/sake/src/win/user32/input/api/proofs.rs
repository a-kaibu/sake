//! 隠れた枠つきのウィンドウを見せる形 (`framed_show`) の性質。Windows 実機との照合は guest/showframed.c・guest/showplain.c・
//! guest/showpopcap.c の縦断試験。

use super::{FramedShow, framed_show};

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

/// もう活性のウィンドウの SW_SHOW (5) は送らない。他は拒む。任意の命令・活性・形。
#[kani::proof]
#[kani::unwind(1)]
fn user_show_activates() {
    use super::{ActiveNow, FramedShow, show_activates};
    let command: u32 = kani::any();
    let active = match kani::any::<u8>() % 3 {
        0 => ActiveNow::Nobody,
        1 => ActiveNow::This,
        _ => ActiveNow::Other,
    };
    let shape = match kani::any::<u8>() % 5 {
        0 => FramedShow::MenuBar,
        1 => FramedShow::EmptyPopup,
        2 => FramedShow::AfterSizeMove,
        3 => FramedShow::WithoutMenuBar,
        _ => FramedShow::PopupWithArea,
    };
    let got = show_activates(command, active, shape);
    assert_eq!(got == Ok(true), command == 10 && active == ActiveNow::Nobody);
    assert_eq!(got == Ok(false), (command == 5 || command == 10) && active == ActiveNow::This && shape == FramedShow::WithoutMenuBar);
}
