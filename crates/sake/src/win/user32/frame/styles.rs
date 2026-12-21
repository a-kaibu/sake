//! 重なるウィンドウの様式の決め方 (CreateWindowExA)。

use super::{OVERLAPPED_STYLES, WS_CAPTION, WS_DLGFRAME};

/// 重なるウィンドウの様式 `style` の、作った後の様式 (WS_CLIPSIBLINGS を足す前)。
///
/// # 契約
/// - 拒む: [`OVERLAPPED_STYLES`] の外のビットか、題名の欄の無い、0 でも WS_DLGFRAME だけでもない様式 (Windows で測っていない) なら `None`
/// - 後: 題名の欄のある様式はそのまま。様式 0 (WS_OVERLAPPED) と WS_DLGFRAME だけの様式は題名の欄 (WS_CAPTION) にする (guest/ovlzero.golden と guest/bootdlg.golden の style 0x04c00000) @test(sake::guests ovlzero::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows) @kani(user_overlapped_style)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
#[must_use]
pub const fn overlapped_style(style: u32) -> Option<u32> {
    if style == 0 || style == WS_DLGFRAME {
        return Some(WS_CAPTION);
    }
    if style & !OVERLAPPED_STYLES != 0 || style & WS_CAPTION != WS_CAPTION {
        return None;
    }
    Some(style)
}
