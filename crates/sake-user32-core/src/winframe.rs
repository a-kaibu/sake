//! 様式から決まるウィンドウの枠 (AdjustWindowRect・AdjustWindowRectEx と、ウィンドウを作るときの枠) と、その二つの関数。
//!
//! 枠の幅の数値は、実行ファイルの版と GetSystemMetrics の値で呼ぶ側が決める ([`Frames`])。

pub mod calls;
#[cfg(test)]
mod tests;

use crate::cases::User32Case;
use crate::insets::{Insets, Widths, framed};
use crate::styles::{WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE};
use crate::template::Styles;

/// WS_EX_DLGMODALFRAME。
const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
/// WS_EX_TOPMOST。
pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
/// WS_EX_ACCEPTFILES。
const WS_EX_ACCEPTFILES: u32 = 0x0000_0010;
/// WS_EX_TOOLWINDOW (枠の無いポップアップでは作るときのメッセージも長方形も変えない。Windows 実機 guest/toolpopup.golden)。
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
/// WS_EX_WINDOWEDGE。
pub const WS_EX_WINDOWEDGE: u32 = 0x0000_0100;
/// WS_EX_CLIENTEDGE。
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
/// WS_EX_CONTROLPARENT。
pub const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;
/// WS_EX_APPWINDOW。
pub const WS_EX_APPWINDOW: u32 = 0x0004_0000;
/// WS_EX_LAYERED。重ね方の様式で、枠には関わらない。
pub const WS_EX_LAYERED: u32 = 0x0008_0000;

/// 枠の無いポップアップを作れると測った拡張の様式か。
///
/// # 契約
/// - 後: WS_EX_LAYERED の他が、無いか WS_EX_TOPMOST だけか WS_EX_TOOLWINDOW だけなら真 @test(a_bare_popup_takes_one_measured_style) @test(sake::guests layered::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(u32) -> bool)]
pub const fn bare_popup(ex_style: u32) -> bool {
    let rest = ex_style & !WS_EX_LAYERED;
    rest == 0 || rest == WS_EX_TOPMOST || rest == WS_EX_TOOLWINDOW
}
/// 様式の下の語。意味はウィンドウのクラスが決め (TTS_* など)、枠には関わらない (guest/tooltip.golden)。
pub const CLASS_STYLES: u32 = 0xFFFF;
/// 枠の幅を決める様式と、枠に関わらない様式 (これら以外の様式の枠は測っていない)。
const KNOWN_STYLES: u32 = WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
/// 枠の大きさを変えない拡張の様式。
///
/// WS_EX_ACCEPTFILES・WS_EX_CONTROLPARENT・WS_EX_APPWINDOW (Windows 実機 guest/exbits.golden:
/// AdjustWindowRectEx の長方形も、作った重なるウィンドウの長方形も拡張の様式 0 と同じで、GetWindowLongA はそのまま返す) と
/// WS_EX_TOPMOST (guest/bootdlg.golden の made.win)。
pub const FRAME_NEUTRAL_EX: u32 = WS_EX_TOPMOST | WS_EX_ACCEPTFILES | WS_EX_CONTROLPARENT | WS_EX_APPWINDOW;

/// 最小化・最大化のボタンも大きさを変える枠も無い、題名の欄のある重なる道具のウィンドウ (guest/ownedtool.golden の form) の様式。
const TOOL_STYLES: u32 = WS_CAPTION | WS_SYSMENU | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;

/// 測った道具のウィンドウか。
///
/// 様式 `style` が題名の欄・システムメニュー (と WS_CLIPSIBLINGS・WS_CLIPCHILDREN) だけで、拡張の様式
/// `ex_style` が WS_EX_TOOLWINDOW (と作ると足される WS_EX_WINDOWEDGE) だけ。枠は題名の欄のある重なるウィンドウと同じで、
/// WM_NCACTIVATE の既定の処理はアイコンを尋ねない (guest/ownedtool.golden)。
///
/// # 契約
/// - 後: 上の答え @test(a_tool_window_has_only_the_caption_styles) @test(sake::guests ownedtool::the_default_host_matches_windows)
#[must_use]
pub const fn tool_window(Styles { style, ex_style }: Styles) -> bool {
    ex_style & !WS_EX_WINDOWEDGE == WS_EX_TOOLWINDOW && style & !(TOOL_STYLES | WS_VISIBLE) == 0 && style & WS_CAPTION == WS_CAPTION && style & WS_SYSMENU != 0
}

/// 測ったダイアログの枠のウィンドウか。
///
/// 様式 `style` に題名の欄があって大きさを変える枠と最大化のボタンが無く、拡張の様式 `ex_style` が WS_EX_DLGMODALFRAME (と作ると足される
/// WS_EX_WINDOWEDGE) だけ。枠は題名の欄のあるウィンドウと同じで、アイコンを置くまで枠を描き直すたびにアイコンを尋ねる
/// (guest/wizpop.golden)。
///
/// # 契約
/// - 後: 上の答え @test(a_modal_window_has_a_caption_and_no_sizing) @test(sake::guests wizpop::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(Styles) -> bool)]
pub const fn modal_window(Styles { style, ex_style }: Styles) -> bool {
    ex_style & !WS_EX_WINDOWEDGE == WS_EX_DLGMODALFRAME && style & WS_CAPTION == WS_CAPTION && style & (WS_THICKFRAME | WS_MAXIMIZEBOX) == 0
}

/// 枠の幅を決める数値。
#[derive(Clone, Copy)]
pub struct Frames {
    /// 様式ごとの枠の幅と、題名の欄・メニューの高さ。
    pub widths: Widths,
    /// WS_EX_CLIENTEDGE の縁の幅。
    pub edge: i32,
}

/// 様式 `styles` とメニューの有無 `menu` の枠。
///
/// # Errors
/// 測っていない様式。
///
/// # 契約
/// - 拒む: 測っていない様式 (WS_CHILD、スクロールバー、WS_EX_WINDOWEDGE・WS_EX_CLIENTEDGE と枠に関わらない [`FRAME_NEUTRAL_EX`] と、枠の無い様式か [`tool_window`] の WS_EX_TOOLWINDOW 以外の拡張の様式など)
/// - 後: [`framed`] の幅に、WS_EX_CLIENTEDGE なら四辺の縁を足す @test(only_the_client_edge_adds_an_edge) @test(sake::guests toolpopup::the_default_host_matches_windows) @test(sake::guests exbits::the_default_host_matches_windows)
pub const fn window_frame(frames: Frames, styles: Styles, menu: bool) -> Result<Insets, User32Case> {
    let Styles { style, ex_style } = styles;
    if style & !(KNOWN_STYLES | CLASS_STYLES) != 0 {
        return Err(User32Case::UnmeasuredStyleFrame);
    }
    if ex_style & !(WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_LAYERED | FRAME_NEUTRAL_EX | WS_EX_TOOLWINDOW) != 0 && !tool_window(styles) && !modal_window(styles) {
        return Err(User32Case::UnmeasuredExtendedStyleFrame);
    }
    Ok(Insets { edge: if ex_style & WS_EX_CLIENTEDGE != 0 { frames.edge } else { 0 }, ..framed(style, menu, frames.widths) })
}
