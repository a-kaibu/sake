//! 道具のウィンドウ (WS_EX_TOOLWINDOW)・ダイアログの枠のウィンドウ (WS_EX_DLGMODALFRAME)・ポップアップの様式。

use crate::win::cases::User32Case;
use super::{CAPTIONED_POPUP_BODY, WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE};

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
pub const fn modal_window(style: u32, ex_style: u32) -> bool {
    ex_style & !WS_EX_WINDOWEDGE == WS_EX_DLGMODALFRAME && style & WS_CAPTION == WS_CAPTION && style & (WS_THICKFRAME | WS_MAXIMIZEBOX) == 0
}

/// 様式 `style`・拡張の様式 `ex_style` で作るポップアップに付く拡張の様式と、WM_GETMINMAXINFO を送るか。
///
/// # 契約
/// - 拒む: WS_POPUP・WS_CLIPCHILDREN・WS_CLIPSIBLINGS の他が、枠の無いもの、題名の欄、題名の欄とシステムメニュー、それに最小化のボタン、それに最大化のボタンか大きさを変える枠 (か両方) を足したもの以外なら `OtherThanHiddenPopup`。枠の無いものの拡張の様式と、題名の欄のあるものの WS_EX_WINDOWEDGE と [`modal_window`] 以外の拡張の様式 (Windows で測っていない) なら `ExtendedStyle`
/// - 後: 枠の無いものは (0, 偽)。題名の欄のあるものは渡した拡張の様式に WS_EX_WINDOWEDGE を足したものと、大きさを変える枠があるときだけ真 @test(sake::guests popsized::the_default_host_matches_windows) @test(sake::guests wizpop::the_default_host_matches_windows) @kani(user_popup_frame)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Result<(u32, bool), User32Case>)]
pub const fn popup_frame(style: u32, ex_style: u32) -> Result<(u32, bool), User32Case> {
    let body = style & !(WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS);
    let sized = body & !(WS_MAXIMIZEBOX | WS_THICKFRAME) == CAPTIONED_POPUP_BODY;
    let plain = body == WS_CAPTION || body == WS_CAPTION | WS_SYSMENU;
    if body != 0 && !sized && !plain {
        return Err(User32Case::OtherThanHiddenPopup);
    }
    if ex_style == 0 && body == 0 {
        return Ok((0, false));
    }
    if body == 0 || ex_style & !WS_EX_WINDOWEDGE != 0 && !modal_window(style, ex_style) {
        return Err(User32Case::ExtendedStyle);
    }
    Ok((ex_style | WS_EX_WINDOWEDGE, body & WS_THICKFRAME != 0))
}
