//! 隠れた枠つきのウィンドウを見せる形 (`framed_show`) の性質。Windows 実機との照合は guest/showframed.c・
//! guest/showpopcap.c の縦断試験。

use super::{FramedShow, framed_show};

/// 測った二つの形 (メニューの行のある送っていないウィンドウと、メニューの行の無い送った大きさ 0 のポップアップ) だけを
/// 見せ、他の全ての組は測っていない形になる。
#[kani::proof]
#[kani::unwind(1)]
fn user_framed_show() {
    let menu: bool = kani::any();
    let pending: bool = kani::any();
    let empty: bool = kani::any();
    let shown = matches!(framed_show(menu, pending, empty), FramedShow::MenuBar | FramedShow::EmptyPopup);
    assert_eq!(shown, (menu && pending) || (!menu && !pending && empty));
    assert_eq!(framed_show(menu, pending, empty) == FramedShow::MenuBar, menu && pending);
}
