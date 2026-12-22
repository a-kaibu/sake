//! 道具のウィンドウ (WS_EX_TOOLWINDOW) の様式。

use super::{WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_WINDOWEDGE, WS_SYSMENU, WS_VISIBLE};

/// WS_EX_TOOLWINDOW。
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
/// 最小化・最大化のボタンも大きさを変える枠も無い、題名の欄のある重なる道具のウィンドウ (guest/ownedtool.golden の form) の様式。
const TOOL_STYLES: u32 = WS_CAPTION | WS_SYSMENU | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;

/// 測った道具のウィンドウか。
///
/// 様式 `style` が題名の欄・システムメニュー (と WS_CLIPSIBLINGS・WS_CLIPCHILDREN) だけで、拡張の様式
/// `ex_style` が WS_EX_TOOLWINDOW (と作ると足される WS_EX_WINDOWEDGE) だけ。枠は題名の欄のある重なるウィンドウと同じで、
/// WM_NCACTIVATE の既定の処理はアイコンを尋ねない (guest/ownedtool.golden)。
///
/// # 契約
/// - 後: 上の答え @test(sake::guests ownedtool::the_default_host_matches_windows) @kani(user_tool_window)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> bool)]
pub const fn tool_window(style: u32, ex_style: u32) -> bool {
    ex_style & !WS_EX_WINDOWEDGE == WS_EX_TOOLWINDOW && style & !(TOOL_STYLES | WS_VISIBLE) == 0 && style & WS_CAPTION == WS_CAPTION && style & WS_SYSMENU != 0
}
