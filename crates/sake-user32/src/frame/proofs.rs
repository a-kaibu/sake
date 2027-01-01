//! ウィンドウの様式と長方形の性質。

use crate::Rect;

/// 題名の欄のある様式: WS_BORDER と WS_DLGFRAME が共に立つ。
#[kani::proof]
#[kani::unwind(1)]
fn user_captioned_style() {
    let style: u32 = kani::any();
    assert_eq!(crate::frame::captioned(style), style & 0x0080_0000 != 0 && style & 0x0040_0000 != 0);
}
