//! 道具のウィンドウ (WS_EX_TOOLWINDOW)・ダイアログの枠のウィンドウ (WS_EX_DLGMODALFRAME)・ポップアップの様式。

use sake_user32_core::template::Styles;
use super::{WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_TOOLWINDOW, WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE};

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
pub const fn tool_window(Styles { style, ex_style }: Styles) -> bool {
    ex_style & !WS_EX_WINDOWEDGE == WS_EX_TOOLWINDOW && style & !(TOOL_STYLES | WS_VISIBLE) == 0 && style & WS_CAPTION == WS_CAPTION && style & WS_SYSMENU != 0
}

/// WS_EX_DLGMODALFRAME。
const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;

/// 測ったダイアログの枠のウィンドウか。
///
/// 様式 `style` に題名の欄があって大きさを変える枠と最大化のボタンが無く、拡張の様式 `ex_style` が WS_EX_DLGMODALFRAME (と作ると足される
/// WS_EX_WINDOWEDGE) だけ。枠は題名の欄のあるウィンドウと同じで、アイコンを置くまで枠を描き直すたびにアイコンを尋ねる
/// (guest/wizpop.golden)。
///
/// # 契約
/// - 後: 上の答え @test(sake::guests wizpop::the_default_host_matches_windows) @kani(user_modal_window)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> bool)]
pub const fn modal_window(Styles { style, ex_style }: Styles) -> bool {
    ex_style & !WS_EX_WINDOWEDGE == WS_EX_DLGMODALFRAME && style & WS_CAPTION == WS_CAPTION && style & (WS_THICKFRAME | WS_MAXIMIZEBOX) == 0
}
