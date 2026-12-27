//! WM_SYSCOMMAND の既定の処理 (Windows 実機 guest/sysclose.golden)。
//!
//! 番号は wParam の全体から下位の 4 ビットを除いたもの。SC_CLOSE はウィンドウの様式・クラスの CS_NOCLOSE・システムメニューの項目の灰色を見ずに
//! WM_CLOSE を送り、システムの番号でない番号は何もしない。止まっているウィンドウと、マウスを捕まえたウィンドウのある間は、どの番号も何もしない。
//! 答えは 0 で、最後のエラーは変えない (WM_CLOSE の処理が変えれば別)。

use crate::seq::Words;
use super::api::WM_CLOSE;
use super::family::WS_DISABLED;
use super::seq::{self, Done, Send, Step};
use super::{Hwnd, User};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use crate::menu::tracking::BarStart;
use sake::win::ctx::Ctx;

/// WM_SYSCOMMAND。
pub(super) const WM_SYSCOMMAND: u32 = 0x0112;
/// SC_CLOSE。
const SC_CLOSE: u32 = 0xF060;
/// SC_MOUSEMENU の下位の 4 ビットに HTMENU を足した番号 (guest/menubar.golden)。
pub(crate) const SC_MOUSEMENU_BAR: u32 = 0xF095;
/// SC_KEYMENU。
pub(crate) const SC_KEYMENU: u32 = 0xF100;
/// SC_RESTORE。
pub(crate) const SC_RESTORE: u32 = 0xF120;
/// SC_SIZE (最も小さいシステムの番号) と SC_CONTEXTHELP (最も大きい番号)。番号は 0x10 おき。
const SC_FIRST: u32 = 0xF000;
const SC_LAST: u32 = 0xF180;

/// WM_SYSCOMMAND の番号の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    /// 閉じる (SC_CLOSE)。
    Close,
    /// 他のシステムの番号。
    System,
    /// システムの番号でない。
    Own,
}

/// WM_SYSCOMMAND の wParam `wparam` の番号の種類。
///
/// # 契約
/// - 後: 下位の 4 ビットを除いて SC_CLOSE なら `Close`、他の SC_SIZE から SC_CONTEXTHELP までなら `System`、上位の語があるか範囲の外なら `Own` @kani(user_system_command_kind) @test(sake::guests sysclose::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (比べるだけ)
pub(super) const fn command(wparam: u32) -> Command {
    match wparam & !0xF {
        SC_CLOSE => Command::Close,
        SC_FIRST..=SC_LAST => Command::System,
        _ => Command::Own,
    }
}

/// WM_SYSCOMMAND の既定の処理。
///
/// # 契約
/// - 拒む: 動いていてマウスを捕まえていないウィンドウへの、SC_CLOSE と最小化したウィンドウの SC_RESTORE の他のシステムの番号は `Unsupported`。列を処理できなければ `End`
/// - 後: 上の説明の通りの WM_CLOSE と答え、最小化したウィンドウの SC_RESTORE は SW_RESTORE と同じ列 @test(sake::guests minimize::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WM_CLOSE を送る途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (比べて送るだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn system_command(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, wparam: u32, lparam: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let user = ctx.dll();
    if user.desktop.capture.is_some() || user.window(hwnd.0).is_none_or(|window| window.style & WS_DISABLED != 0) {
        return Ok(Reply::Return(0));
    }
    match command(wparam) {
        Command::Close => seq::run(ctx, at.thread, vec![Step::Send(Send::values(hwnd, Words { message: WM_CLOSE, wparam: 0, lparam: 0 }))], Done::Value(0)),
        Command::System if wparam & !0xF == SC_RESTORE && ctx.dll().iconics.minimized(hwnd) => crate::iconic::restore(ctx, "DefWindowProcA", hwnd, 0),
        // メニューの行のクリック (lParam は画面の点)。
        Command::System if wparam == SC_MOUSEMENU_BAR => crate::menu::tracking::bar_track(ctx, hwnd, BarStart::Click(crate::defproc::point(lparam))),
        // Alt を離したとき (lParam は 0。文字を持つ SC_KEYMENU は測っていない)。
        Command::System if wparam == SC_KEYMENU && lparam == 0 => crate::menu::tracking::bar_track(ctx, hwnd, BarStart::Alt),
        Command::System => Err(unsupported("DefWindowProcA", User32Case::SystemCommand)),
        Command::Own => Ok(Reply::Return(0)),
    }
}

#[cfg(kani)]
mod proofs;
