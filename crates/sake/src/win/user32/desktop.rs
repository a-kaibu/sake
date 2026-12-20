//! デスクトップのウィンドウ (user32 の `GetDesktopWindow`)。
//!
//! Windows 実機 (guest/desktopwin.golden) で測った: GetDesktopWindow は全てのプロセスに同じハンドル (CI の実機で
//! 0x0001000C) を返し、最後のエラーは変えず、プロセスで一度だけの準備 (最初の GetSystemMetrics) も済ませない。
//! IsWindow は真、GetWindowRect と GetClientRect は画面の全体 (0,0)-(SM_CXSCREEN,SM_CYSCREEN)、様式は
//! WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN、拡張の様式は 0。
//!
//! デスクトップはプロセスのウィンドウの表に入れない (EnumWindows・FindWindowA・メッセージの送り先にならない)。
//! 表のウィンドウのハンドルは [`DESKTOP`] を飛ばして作る ([`super::User::take_hwnd`])。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::user32::input::SCREEN;
use crate::win::user32::Rect;

/// 関数の表。
pub static APIS: [Api; 1] = [
    api!(User32, "GetDesktopWindow", get_desktop_window, crate::win::api::FirstUse::CALLED),
];

/// デスクトップのウィンドウのハンドル (CI の Windows 実機の値)。
pub const DESKTOP: u32 = 0x0001_000C;
/// デスクトップの様式 (WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN)。
const DESKTOP_STYLE: u32 = 0x9600_0000;
/// GWL_STYLE。
const GWL_STYLE: u32 = (-16i32).cast_unsigned();
/// GWL_EXSTYLE。
const GWL_EXSTYLE: u32 = (-20i32).cast_unsigned();

/// デスクトップの長方形 (画面の全体、ウィンドウとクライアントで同じ)。
///
/// # 契約
/// - 後: (0,0)-(SM_CXSCREEN,SM_CYSCREEN) (guest/desktopwin.golden の window・client) @test(sake::guests desktopwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数を持たない
#[flux_rs::sig(fn() -> Rect)]
#[must_use]
pub const fn desktop_rect() -> Rect {
    Rect { left: 0, top: 0, right: SCREEN.x, bottom: SCREEN.y }
}

/// デスクトップの GetWindowLongA の番号 `index` の値。
///
/// # 契約
/// - 拒む: GWL_STYLE・GWL_EXSTYLE の他 (Windows で測っていない) は `None`
/// - 後: GWL_STYLE は WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN、GWL_EXSTYLE は 0 @kani(user_desktop_longs)
///
/// 篩型で絞らない: 番号はどの値でも (表と比べるだけ)
#[flux_rs::sig(fn(u32) -> Option<u32>)]
#[must_use]
pub const fn desktop_long(index: u32) -> Option<u32> {
    match index {
        GWL_STYLE => Some(DESKTOP_STYLE),
        GWL_EXSTYLE => Some(0),
        _ => None,
    }
}

/// `GetDesktopWindow()`。
///
/// # 契約
/// - 拒む: なし
/// - 後: [`DESKTOP`] を返す。最後のエラーは変えない @test(sake::guests desktopwin::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<User>, ()) -> Result<Reply, End>)]
const fn get_desktop_window(_ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(DESKTOP))
}
