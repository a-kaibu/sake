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
