//! スクロールバーの様式のあるウィンドウの、クライアントの長方形。

use super::{SM_CXVSCROLL, SM_CYHSCROLL, WS_HSCROLL, WS_VSCROLL};
use crate::win::user32::Rect;

/// 枠の内側 `client` の右と下から、様式 `style` のスクロールバーを除いたクライアントの長方形。
///
/// # 契約
/// - 拒む: 枠の内側がバーより大きくなければ `None`
/// - 後: WS_VSCROLL なら右から SM_CXVSCROLL、WS_HSCROLL なら下から SM_CYHSCROLL を除いた長方形 @kani(user_frame_without_bars) @test(sake::guests wizform::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形と様式はどの値でも (桁あふれは拒む)
#[flux_rs::spec(fn(Rect, u32) -> Option<Rect>)]
pub(in crate::win::user32) const fn without_bars(client: Rect, style: u32) -> Option<Rect> {
    let mut inner = client;
    if style & WS_VSCROLL != 0 {
        let Some(right) = client.right.checked_sub(SM_CXVSCROLL) else { return None };
        if right <= client.left {
            return None;
        }
        inner.right = right;
    }
    if style & WS_HSCROLL != 0 {
        let Some(bottom) = client.bottom.checked_sub(SM_CYHSCROLL) else { return None };
        if bottom <= client.top {
            return None;
        }
        inner.bottom = bottom;
    }
    Some(inner)
}
