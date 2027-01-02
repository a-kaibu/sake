//! 重なるウィンドウと見えるポップアップの様式の決め方 (CreateWindowExA)。

#[cfg(kani)]
mod proofs;

use sake_user32_core::control::calc::Bit;
use sake_user32_core::template::Styles;
use super::{CAPTIONED_POPUP_BODY, OVERLAPPED_STYLES, WS_BORDER, WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_DLGFRAME, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME, modal_window};
use crate::cases::User32Case;
use sake_geom::Size;

pub(super) use sake_user32_core::winframe::CLASS_STYLES;
use sake_user32_core::winframe::WS_EX_CONTROLPARENT;

/// 重なるウィンドウの様式 `style` の、作った後の様式 (WS_CLIPSIBLINGS を足す前)。
///
/// # 契約
/// - 拒む: 下の語 ([`CLASS_STYLES`]) の他に [`OVERLAPPED_STYLES`] の外のビットがあるか、題名の欄の無い、0 でも WS_DLGFRAME だけでもない様式 (Windows で測っていない) なら `None`
/// - 後: 題名の欄のある様式はそのまま。様式 0 (WS_OVERLAPPED) と WS_DLGFRAME だけの様式は題名の欄 (WS_CAPTION) にする (guest/ovlzero.golden と guest/bootdlg.golden の style 0x04c00000) 下の語は残す @test(sake::guests tooltip::the_default_host_matches_windows) @test(sake::guests ovlzero::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows) @kani(user_overlapped_style)
#[must_use]
pub const fn overlapped_style(style: u32) -> Option<u32> {
    let framing = Bit { mask: CLASS_STYLES, on: false }.applied(style);
    if framing == 0 || framing == WS_DLGFRAME {
        return Some(WS_CAPTION | sake_user32_core::masks::Mask(CLASS_STYLES).kept(style));
    }
    if framing & !OVERLAPPED_STYLES != 0 || framing & WS_CAPTION != WS_CAPTION {
        return None;
    }
    Some(style)
}

/// WS_VISIBLE で作るポップアップの、測った形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisiblePopup {
    /// 持ち主の無い、題名の欄のある大きさ 0 のもの (guest/createvis.golden の visible)。
    Unowned,
    /// 持ち主のある、縁 (WS_BORDER) だけの幅 0 のもの (guest/showpopup.golden) か、ダイアログの枠 (WS_DLGFRAME) だけのもの (guest/childowner.golden)。
    Owned,
}

/// WS_VISIBLE で作るポップアップの様式 `style` (WS_VISIBLE を除いたもの) と大きさ `size` が測った形ならどれか。
///
/// # 契約
/// - 後: WS_POPUP・WS_CLIPCHILDREN・WS_CLIPSIBLINGS の他が題名の欄・システムメニュー・最小化のボタンちょうどで大きさが 0 なら `Unowned`、WS_BORDER ちょうどで幅が 0 か WS_DLGFRAME ちょうどなら `Owned`、他は `None` @test(sake::guests createvis::the_default_host_matches_windows) @test(sake::guests showpopup::the_default_host_matches_windows) @test(sake::guests childowner::the_default_host_matches_windows) @kani(user_visible_popup)
#[must_use]
pub const fn visible_popup(style: u32, size: Size<u32>) -> Option<VisiblePopup> {
    if style & !(WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS) == CAPTIONED_POPUP_BODY && size.width == 0 && size.height == 0 {
        Some(VisiblePopup::Unowned)
    } else if style & !(WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS) == WS_BORDER && size.width == 0 || style & !(WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS) == WS_DLGFRAME {
        Some(VisiblePopup::Owned)
    } else {
        None
    }
}

/// ポップアップの様式 `style` と渡した拡張の様式 `ex_style` の、作ったウィンドウの拡張の様式と、WM_GETMINMAXINFO を送るか。
///
/// # 契約
/// - 拒む: 道具のウィンドウの大きさを変える枠だけのものを除き、WS_POPUP・WS_CLIPCHILDREN・WS_CLIPSIBLINGS の他が、枠の無いもの、縁 (WS_BORDER) だけのもの (拡張の様式は 0 だけ)、ダイアログの枠 (WS_DLGFRAME) だけのもの (拡張の様式は 0 か WS_EX_WINDOWEDGE だけ)、題名の欄、題名の欄とシステムメニュー、それに大きさを変える枠 (と最大化のボタン)、最小化のボタン、それに最大化のボタンか大きさを変える枠 (か両方) を足したもの以外なら `OtherThanHiddenPopup`。拡張の様式が 0 と、枠の無いものの WS_EX_TOPMOST か WS_EX_TOOLWINDOW、題名の欄のあるものの WS_EX_WINDOWEDGE、[`modal_window`]、題名の欄のあるものの WS_EX_TOOLWINDOW、題名の欄・システムメニュー・最小化のボタンだけのものの WS_EX_APPWINDOW、大きさを変える枠のある道具のウィンドウの WS_EX_CONTROLPARENT の他なら `ExtendedStyle`
/// - 後: 枠の無いものは (渡した拡張の様式, 偽) @test(sake::guests toolpopup::the_default_host_matches_windows)。題名の欄のあるものは渡した拡張の様式に WS_EX_WINDOWEDGE を足したもの (guest/bgiwin.golden・wizpop.golden) と、大きさを変える枠があるときだけ真 @test(sake::guests popsized::the_default_host_matches_windows) @test(sake::guests wizpop::the_default_host_matches_windows) @test(sake::guests restylechild::the_default_host_matches_windows) @test(sake::guests childowner::the_default_host_matches_windows) @kani(user_popup_frame)
pub(crate) const fn popup_frame(style: u32, ex_style: u32) -> Result<(u32, bool), User32Case> {
    let body = Bit { mask: WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, on: false }.applied(style);
    let sized = body & !(WS_MAXIMIZEBOX | WS_THICKFRAME) == CAPTIONED_POPUP_BODY;
    if body == 0 {
        return if ex_style == 0 || ex_style == WS_EX_TOPMOST || ex_style == WS_EX_TOOLWINDOW { Ok((ex_style, false)) } else { Err(User32Case::ExtendedStyle) };
    }
    // 道具のウィンドウの枠は他のウィンドウと同じ (guest/toolframe.golden)。
    let tool = ex_style & !WS_EX_WINDOWEDGE == WS_EX_TOOLWINDOW;
    if body == WS_THICKFRAME && tool {
        return Ok((ex_style | WS_EX_WINDOWEDGE, true));
    }
    let resizable = body & !WS_MAXIMIZEBOX == WS_CAPTION | WS_SYSMENU | WS_THICKFRAME;
    if body == WS_BORDER {
        return if ex_style == 0 { Ok((ex_style, false)) } else { Err(User32Case::ExtendedStyle) };
    }
    // ダイアログの枠だけのものは、拡張の様式 0 だけを測った (guest/childowner.golden)。
    if body == WS_DLGFRAME {
        return if ex_style & !WS_EX_WINDOWEDGE == 0 { Ok((ex_style | WS_EX_WINDOWEDGE, false)) } else { Err(User32Case::ExtendedStyle) };
    }
    if !sized && !resizable && body != WS_CAPTION && body != WS_CAPTION | WS_SYSMENU {
        return Err(User32Case::OtherThanHiddenPopup);
    }
    let on_taskbar = body == CAPTIONED_POPUP_BODY && ex_style == WS_EX_APPWINDOW;
    // 大きさを変えられる道具のウィンドウは WS_EX_CONTROLPARENT も持てる (guest/restylechild.golden の made)。
    let grouped = resizable && ex_style & !WS_EX_WINDOWEDGE == WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT;
    if ex_style & !WS_EX_WINDOWEDGE != 0 && !on_taskbar && !tool && !grouped && !modal_window(Styles { style, ex_style }) {
        return Err(User32Case::ExtendedStyle);
    }
    Ok((ex_style | WS_EX_WINDOWEDGE, body & WS_THICKFRAME != 0))
}
