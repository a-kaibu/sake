//! 重なるウィンドウと見えるポップアップの様式の決め方 (CreateWindowExA)。

#[cfg(kani)]
mod proofs;

use super::{CAPTIONED_POPUP, CAPTIONED_POPUP_BODY, OVERLAPPED_STYLES, WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_DLGFRAME, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME};
use crate::win::cases::User32Case;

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

/// 題名の欄・システムメニュー・最小化のボタンのあるポップアップ (実機で測った Delphi の TApplication の様式) か。
///
/// # 契約
/// - 後: WS_POPUP があり、WS_POPUP と WS_CLIPCHILDREN の他が `CAPTIONED_POPUP` なら真 @test(the_delphiapp_scenario_translated_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> bool)]
pub const fn is_captioned_popup(style: u32) -> bool {
    style & WS_POPUP != 0 && style & !(WS_POPUP | WS_CLIPCHILDREN) == CAPTIONED_POPUP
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

/// ポップアップの様式 `style` と渡した拡張の様式 `ex_style` の、作ったウィンドウの拡張の様式と、WM_GETMINMAXINFO を送るか。
///
/// # 契約
/// - 拒む: 拡張の様式は 0 と、枠の無いものの WS_EX_TOOLWINDOW、題名の欄・システムメニュー・最小化のボタンだけのものの WS_EX_APPWINDOW の他は `ExtendedStyle`。WS_POPUP・WS_CLIPCHILDREN・WS_CLIPSIBLINGS の他が、枠の無いもの、題名の欄だけのもの、題名の欄とシステムメニュー、それに最小化のボタンを足したもの、それに最大化のボタンか大きさを変える枠 (か両方) を足したもの以外は `OtherThanHiddenPopup` (どちらも Windows で測っていない)
/// - 後: 枠の無いものは渡した拡張の様式 (0 か WS_EX_TOOLWINDOW) と偽 @test(sake::guests toolpopup::the_default_host_matches_windows)。題名の欄のあるものは渡した拡張の様式に WS_EX_WINDOWEDGE を足したもの (guest/bgiwin.golden) と、大きさを変える枠があるときだけ真 (guest/popsized.golden の maximizable・captioned・thick・plain、題名の欄だけのものは guest/childnest.golden の parent、システムメニューとのものは guest/oncecapmove.golden の menu) @test(sake::guests bgiwin::the_default_host_matches_windows) @test(sake::guests popsized::the_default_host_matches_windows) @test(sake::guests childnest::the_default_host_matches_windows) @kani(user_popup_frame)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Result<(u32, bool), User32Case>)]
pub(in crate::win::user32) const fn popup_frame(style: u32, ex_style: u32) -> Result<(u32, bool), User32Case> {
    let body = style & !(WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS);
    if ex_style != 0 && !(body == 0 && ex_style == WS_EX_TOOLWINDOW) && !(body == CAPTIONED_POPUP_BODY && ex_style == WS_EX_APPWINDOW) {
        return Err(User32Case::ExtendedStyle);
    }
    if body == 0 {
        return Ok((ex_style, false));
    }
    if body & !WS_SYSMENU == WS_CAPTION || body & !(WS_MAXIMIZEBOX | WS_THICKFRAME) == CAPTIONED_POPUP_BODY {
        return Ok((WS_EX_WINDOWEDGE | ex_style, body & WS_THICKFRAME != 0));
    }
    Err(User32Case::OtherThanHiddenPopup)
}
