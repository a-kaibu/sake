//! 子のウィンドウの非クライアント (縁と題名の欄) の幅。Windows 実機との照合は guest/childframe.golden・childcaption.golden。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
mod drawing;

pub use drawing::{Painter, barred, barred_window, edged_field, frame_style, framed_itself, open_frame, with_bars};

use sake_winapi::error::WinError;

use crate::cases::User32Case;
use crate::dialog::child_edge;
use crate::insets::Insets;
use crate::restyle::WS_CHILD;
use crate::styles::{WS_BORDER, WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_DISABLED, WS_HSCROLL, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE, WS_VSCROLL};
use crate::sysmetrics::{FrameEra, SM_CYCAPTION};
use crate::template::Styles;
use crate::winframe::{CLASS_STYLES, WS_EX_WINDOWEDGE};

const WS_CLIP: u32 = WS_CLIPSIBLINGS | WS_CLIPCHILDREN;
const WS_BARS: u32 = WS_HSCROLL | WS_VSCROLL;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_GROUP: u32 = 0x0002_0000;
const WS_EX_NOPARENTNOTIFY: u32 = 0x0000_0004;
const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;

/// 題名の欄と大きさの枠とシステムメニューのある子 (guest/childcaption.golden) か。棒の幅は枠に含まない。
///
/// # 契約
/// - 後: 上の形なら真 @kani(user_child_insets) @test(a_captioned_child_gains_the_window_edge)
#[must_use]
pub const fn captioned_child(Styles { style, ex_style }: Styles) -> bool {
    let framed = WS_CHILD | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME;
    style & framed == framed && style & !(framed | WS_VISIBLE | WS_CLIP | WS_VSCROLL | CLASS_STYLES) == 0 && ex_style & !WS_EX_WINDOWEDGE == 0
}

/// CreateWindowExA の引数 `args` に足す拡張の様式: 題名の欄のある子には WS_EX_WINDOWEDGE が足され、CREATESTRUCT にも現れる。
///
/// # 契約
/// - 後: [`captioned_child`] なら先頭の拡張の様式に WS_EX_WINDOWEDGE を足し、他は変えない @test(a_captioned_child_gains_the_window_edge) @test(sake::guests childcaption::the_default_host_matches_windows)
#[must_use]
pub const fn styled(args: [u32; 12]) -> [u32; 12] {
    let [ex_style, class_name, title, style, x, y, cx, cy, parent, id, instance, param] = args;
    let ex_style = if captioned_child(Styles { style, ex_style }) { ex_style | WS_EX_WINDOWEDGE } else { ex_style };
    [ex_style, class_name, title, style, x, y, cx, cy, parent, id, instance, param]
}

/// 最初の wParam 0 の WM_NCCALCSIZE の既定の処理が残す最後のエラー: 題名の欄のある子は ERROR_INVALID_HANDLE
/// (guest/childcaption.golden)、他は 0。
///
/// # 契約
/// - 後: 上の値 @test(only_captioned_children_leave_an_error) @test(sake::guests createerr::the_default_host_matches_windows)
#[must_use]
pub const fn sizing_error(style: u32) -> WinError {
    if captioned_child(Styles { style, ex_style: WS_EX_WINDOWEDGE }) { WinError::INVALID_HANDLE } else { WinError::SUCCESS }
}

/// 縁の幅が `border` の、題名の欄のあるウィンドウの枠 (メニューの行は含まない)。
///
/// # 契約
/// - 後: 縁は `border`、上はそれに題名の欄の高さを足したもの @test(sake::guests formedge::the_default_host_matches_windows) @test(sake::guests formedge400::the_default_host_matches_windows) @test(the_captioned_frame_adds_the_caption)
#[must_use]
pub const fn captioned_insets(border: i32) -> Insets {
    Insets { border, top: border.saturating_add(SM_CYCAPTION), edge: 0 }
}

/// WS_EX_STATICEDGE。
const WS_EX_STATICEDGE: u32 = 0x0002_0000;
/// WS_EX_TOOLWINDOW (子の枠には現れない)。
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;

/// 測った様式 `style`・拡張の様式 `ex_style` の子の枠の幅。
///
/// # Errors
///
/// 測っていない様式 (`ChildStyle`)。
///
/// # 契約
/// - 拒む: WS_BORDER と WS_EX_CLIENTEDGE を共に持つか、WS_CHILD の無いか、WS_VISIBLE・WS_DISABLED・WS_CLIPSIBLINGS・WS_CLIPCHILDREN・WS_TABSTOP・WS_GROUP・WS_BORDER・WS_VSCROLL・WS_HSCROLL・クラスの様式 (下の 16 ビット) の他の様式か、WS_VISIBLE と棒を共に持つ様式か、WS_EX_CLIENTEDGE・WS_EX_CONTROLPARENT・WS_EX_TRANSPARENT・WS_EX_NOPARENTNOTIFY・WS_EX_TOOLWINDOW・WS_EX_STATICEDGE の他の拡張の様式なら `ChildStyle`
/// - 後: WS_BORDER なら四辺に 1 の枠 (guest/childframe.golden)。四辺に、WS_EX_CLIENTEDGE なら 2 (guest/ownedtool.golden の first)、WS_EX_STATICEDGE なら 1 を足す (guest/sheetwizard.golden の Static)。無ければ 0 (guest/childwin.golden、WS_TABSTOP は guest/childnest.golden、WS_GROUP は guest/sheetinit.golden、WS_EX_TOOLWINDOW は guest/rebar6.golden)。棒の幅は含まない @test(sake::guests childwin::the_default_host_matches_windows) @test(sake::guests ownedtool::the_default_host_matches_windows) @test(sake::guests sheetinit::the_default_host_matches_windows) @test(sake::guests sheetwizard::the_default_host_matches_windows) @kani(user_child_insets)
pub const fn insets(Styles { style, ex_style }: Styles) -> Result<Insets, User32Case> {
    let styled = style & !(WS_VISIBLE | WS_DISABLED | WS_CLIP | WS_BARS | WS_TABSTOP | WS_GROUP | WS_BORDER | CLASS_STYLES) == WS_CHILD;
    let extended = ex_style & !(WS_EX_CLIENTEDGE | WS_EX_CONTROLPARENT | WS_EX_TRANSPARENT | WS_EX_NOPARENTNOTIFY | WS_EX_TOOLWINDOW | WS_EX_STATICEDGE) == 0;
    let bordered = style & WS_BORDER != 0;
    if captioned_child(Styles { style, ex_style }) {
        return Ok(captioned_insets(FrameEra::sizing()));
    }
    if !styled || !extended || style & WS_VISIBLE != 0 && style & WS_BARS != 0 || bordered && ex_style & WS_EX_CLIENTEDGE != 0 {
        return Err(User32Case::ChildStyle);
    }
    // 縁の幅 (WS_EX_CLIENTEDGE は 2、WS_EX_STATICEDGE は 1) は、枠の様式を持たない子の枠の幅。
    let edge = child_edge(Styles { style: 0, ex_style });
    let border = if bordered { 1 } else { 0 };
    Ok(Insets { border, top: border, edge })
}
