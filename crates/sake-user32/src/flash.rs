//! FlashWindow。決まりは [`sake_user32_core::flash`] (Windows 実機 guest/flashw.golden)。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, unsupported};
use sake::win::args::{Flags, Hwnd};
use sake::win::callback::{Arg, Then};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_user32_core::flash::{Call, Phase, flash};

use crate::api::{send, window_or_fail};
use crate::cases::User32Case;
use crate::User;
use crate::input::WM_NCACTIVATE;

/// 点滅の関数。
pub static APIS: [Api; 1] = [row!(User32, "FlashWindow", portable flash_window)];

/// FlashWindow の 0 でない戻り値 (Windows 実機の値)。
const LIT: u32 = 0x8000;

/// `FlashWindow(hwnd, invert)`。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウと、呼び出しの並びの途中で活性が替わったウィンドウ (測っていない) は `Unsupported`
/// - 後: NULL は ERROR_INVALID_PARAMETER で 0。他は [`flash`] の通りに状態を進め、描く枠があれば WM_NCACTIVATE を送って戻り値を返す @test(sake::guests flashw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を進めた後で送る途中で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Flags)) -> Result<Reply, End>)]
fn flash_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, invert): (Hwnd, Flags)) -> Result<Reply, End> {
    const API: &str = "FlashWindow";
    if hwnd.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let thread = ctx.thread();
    match window_or_fail(ctx, hwnd.0, FALSE)? {
        Ok(window) if window.thread != thread => return Err(unsupported(API, User32Case::OtherThreadsWindow)),
        Ok(_) => {}
        Err(reply) => return Ok(reply),
    }
    let user = ctx.dll_mut();
    let activation = &user.desktop.activation;
    let active = activation.active() == Some(hwnd) && activation.focused() && !activation.behind();
    let phase = match user.flashes.get(&hwnd) {
        Some(&(_, before)) if before != active => return Err(unsupported(API, User32Case::FlashAcrossActivation)),
        Some(&(phase, _)) => phase,
        None => Phase::Start,
    };
    let done = flash(phase, Call { invert: invert.0 != 0, active });
    if done.next == Phase::Start {
        user.flashes.remove(&hwnd);
    } else {
        user.flashes.insert(hwnd, (done.next, active));
    }
    let answer = if done.returns { LIT } else { FALSE };
    match done.draws {
        Some(lit) => send(ctx, hwnd, WM_NCACTIVATE, Arg::Value(u32::from(lit)), Arg::Value(0), Then::Value(answer)),
        None => Ok(Reply::Return(answer)),
    }
}
