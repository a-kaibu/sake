//! 重なるウィンドウと見えるポップアップの様式の決め方 (CreateWindowExA)。

#[cfg(kani)]
mod proofs;

use super::{CAPTIONED_POPUP_BODY, OVERLAPPED_STYLES, WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_DLGFRAME, WS_EX_APPWINDOW, WS_POPUP};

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

/// WS_VISIBLE で作るポップアップの様式 `style` (WS_VISIBLE を除いたもの) と大きさ `size` が測った形か。
///
/// # 契約
/// - 後: WS_POPUP・WS_CLIPCHILDREN・WS_CLIPSIBLINGS の他が題名の欄・システムメニュー・最小化のボタンちょうどで、大きさが 0 なら真 (guest/createvis.golden の visible) @test(sake::guests createvis::the_default_host_matches_windows) @kani(user_visible_popup_measured)
///
/// 篩型で絞らない: 様式と大きさはどの値でも (ビットを比べるだけ)
#[flux_rs::spec(fn(u32, (u32, u32)) -> bool)]
#[must_use]
pub const fn visible_popup_measured(style: u32, size: (u32, u32)) -> bool {
    style & !(WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS) == CAPTIONED_POPUP_BODY && size.0 == 0 && size.1 == 0
}

/// 様式 `style` のポップアップに渡せる拡張の様式 `ex_style` か。
///
/// # 契約
/// - 拒む: 0 と、題名の欄・システムメニュー・最小化のボタンだけのポップアップの WS_EX_APPWINDOW の他 (Windows で測っていない) は `None`
/// - 後: 渡した拡張の様式 @test(sake::guests bgiwin::the_default_host_matches_windows) @kani(user_popup_frame)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<u32>)]
#[must_use]
pub const fn popup_ex(style: u32, ex_style: u32) -> Option<u32> {
    let body = style & !(WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS);
    if ex_style == 0 || (ex_style == WS_EX_APPWINDOW && body == CAPTIONED_POPUP_BODY) { Some(ex_style) } else { None }
}
