//! ウィンドウの様式と長方形の性質。

use crate::Rect;
use crate::frame::bars::without_bars;

/// スクロールバーを除いたクライアントは、任意の様式と長方形で、左上を変えず、WS_VSCROLL (0x200000) と WS_HSCROLL (0x100000) の
/// ある側だけを 17 縮め、縮めた後も幅と高さが残る。
#[kani::proof]
#[kani::unwind(1)]
fn user_frame_without_bars() {
    let client = Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
    let style: u32 = kani::any();
    let (vertical, horizontal) = (style & 0x0020_0000 != 0, style & 0x0010_0000 != 0);
    let wide = i64::from(client.right) - 17 > i64::from(client.left) && client.right.checked_sub(17).is_some();
    let tall = i64::from(client.bottom) - 17 > i64::from(client.top) && client.bottom.checked_sub(17).is_some();
    let fits = (!vertical || wide) && (!horizontal || tall);
    match without_bars(client, style) {
        Some(inner) => {
            assert!(fits && (inner.left, inner.top) == (client.left, client.top));
            assert!(client.right.checked_sub(inner.right) == Some(if vertical { 17 } else { 0 }));
            assert!(client.bottom.checked_sub(inner.bottom) == Some(if horizontal { 17 } else { 0 }));
        }
        None => assert!(!fits),
    }
}

/// 題名の欄のある様式: WS_BORDER と WS_DLGFRAME が共に立つ。
#[kani::proof]
#[kani::unwind(1)]
fn user_captioned_style() {
    let style: u32 = kani::any();
    assert_eq!(crate::frame::captioned(style), style & 0x0080_0000 != 0 && style & 0x0040_0000 != 0);
}
