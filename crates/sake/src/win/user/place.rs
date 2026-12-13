//! ウィンドウを置く関数: SetWindowPos・IsWindowVisible・IsZoomed・GetParent と、SetWindowLongA の様式の書き換え。
//!
//! Windows 実機の順 (guest/sdlwindow.golden、SDL 1.2 が SDL_SetVideoMode でウィンドウを見せる順):
//! 隠れた枠つきのウィンドウへの SetWindowPos(HWND_NOTOPMOST、SWP_NOMOVE | SWP_NOCOPYBITS |
//! SWP_SHOWWINDOW) は、WM_WINDOWPOSCHANGING、WM_GETMINMAXINFO、WM_NCCALCSIZE (wParam 1)、Z 順の
//! WM_WINDOWPOSCHANGING、活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE (0。前面にはしない)・WM_ACTIVATE・
//! フォーカス)、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED (既定の処理が WM_SIZE を送る) の順に
//! 送る。見せた後で、DWM の WM_DWMNCRENDERINGCHANGED が届く。

use super::input::{OTHER_APP_THREAD, SWP_ZORDER, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, deliver};
use super::input_api::OTHER_APP_WINDOW;
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::api::window_or_fail;
use super::{Hwnd, Rect};
use crate::end::End;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::{Env, Reply, Windows};

/// ウィンドウを置く関数。
pub static APIS: [Api; 4] = [
    api!("user32", "SetWindowPos", set_window_pos, 7),
    api!("user32", "IsWindowVisible", is_window_visible, 1),
    api!("user32", "IsZoomed", is_zoomed, 1),
    api!("user32", "GetParent", get_parent, 1),
];

/// HWND_NOTOPMOST。
const HWND_NOTOPMOST: u32 = (-2i32).cast_unsigned();
/// SWP_NOMOVE・SWP_SHOWWINDOW・SWP_NOCOPYBITS。
const SWP_NOMOVE: u32 = 0x0002;
const SWP_SHOWWINDOW: u32 = 0x0040;
const SWP_NOCOPYBITS: u32 = 0x0100;
/// WM_NCCALCSIZE の WINDOWPOS の flags (SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE が付く。Windows 実機)。
const SWP_CALC: u32 = 0x0000_1942;
/// WM_WINDOWPOSCHANGED の flags (Windows 実機)。
const SWP_PLACED: u32 = 0x1000_1142;
/// WM_NCCALCSIZE・WM_GETMINMAXINFO・WM_NCPAINT・WM_ERASEBKGND・WM_DWMNCRENDERINGCHANGED。
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_NCPAINT: u32 = 0x0085;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_DWMNCRENDERINGCHANGED: u32 = 0x031F;
/// WM_STYLECHANGING・WM_STYLECHANGED と、その wParam (GWL_STYLE)。
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;
const GWL_STYLE: u32 = (-16i32).cast_unsigned();

/// # 契約
/// - 前: なし
/// - 拒む: 呼んだスレッドのウィンドウでない、HWND_NOTOPMOST 以外の Z 順、SWP_NOMOVE・SWP_NOCOPYBITS・SWP_SHOWWINDOW 以外の組、見えるか枠の無いウィンドウ、他のアプリが前面か活性のウィンドウがあるときなら `End`
/// - 後: 移す先の長方形 (今の左上と `cx`・`cy`) を覚え、大きさを変えて見せ、前面にせずに活性にする Windows と同じ順の列を始めて TRUE。見せた後の WM_DWMNCRENDERINGCHANGED をスレッドへ積む @test(the_sdlwindow_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 移す先を覚えるか WM_DWMNCRENDERINGCHANGED を積んだ後で列を始める途中で止まる
/// - 順序: 移す先を覚え、WM_DWMNCRENDERINGCHANGED を積んでから列を始める
fn set_window_pos(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, after, x, y, cx, cy, flags]: [u32; 7]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let window = match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    if window.thread != at.thread {
        return Err(unsupported(API, "別のスレッドのウィンドウ"));
    }
    if after != HWND_NOTOPMOST {
        return Err(unsupported(API, "HWND_NOTOPMOST 以外の Z 順"));
    }
    if flags != SWP_NOMOVE | SWP_NOCOPYBITS | SWP_SHOWWINDOW {
        return Err(unsupported(API, "SWP_NOMOVE・SWP_NOCOPYBITS・SWP_SHOWWINDOW 以外の組"));
    }
    if window.visible || window.window == window.client {
        return Err(unsupported(API, "見えるか枠の無いウィンドウ"));
    }
    if !win.user.desktop.focused || win.user.desktop.active.is_some() {
        return Err(unsupported(API, "他のアプリが前面か活性のウィンドウがあるとき"));
    }
    let handle = Hwnd(hwnd);
    let origin = window.window;
    let target = Rect { left: origin.left, top: origin.top, right: origin.left.saturating_add(cx.cast_signed()), bottom: origin.top.saturating_add(cy.cast_signed()) };
    win.user.placing.insert(handle, target);
    deliver(win, env, handle, vec![Step::Send(Send::values(handle, WM_DWMNCRENDERINGCHANGED, 1, 0))])?;
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let pos = |rect, flags| Param::Pos(WindowPos { hwnd: handle, after: OTHER_APP_WINDOW, rect, flags });
    let requested = [x, y, cx, cy].map(u32::cast_signed);
    let steps = vec![
        send(WM_WINDOWPOSCHANGING, Param::Value(0), pos(requested, flags), Check::Nothing),
        send(WM_GETMINMAXINFO, Param::Value(0), Param::MinMax(handle), Check::Track(handle)),
        send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_CALC }, Check::CalcSize(handle)),
        Step::Effect(Effect::Show(handle)),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), pos([0; 4], SWP_ZORDER), Check::Nothing),
        Step::Effect(Effect::ActivateBehind(handle)),
        send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(OTHER_APP_THREAD), Check::Nothing),
        send(WM_NCACTIVATE, Param::Value(0), Param::Value(0), Check::Nothing),
        send(WM_ACTIVATE, Param::Value(1), Param::Value(0), Check::Nothing),
        Step::FocusIfNone(handle),
        send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
        send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_PLACED }, Check::Nothing),
        Step::Effect(Effect::Arranged),
    ];
    seq::run(win, env, at.thread, steps, Done::Value(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 無いウィンドウなら `End`
/// - 後: 見えれば TRUE、隠れていれば FALSE
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn is_window_visible(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    let window = match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    Ok(Reply::Return(u32::from(window.visible)))
}

/// # 契約
/// - 前: なし
/// - 拒む: 無いウィンドウなら `End`
/// - 後: ウィンドウは最大化できない (WS_MAXIMIZE を持たない) ので FALSE
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn is_zoomed(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(_) => Ok(Reply::Return(FALSE)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 親も持ち主も持つウィンドウは作れないので、あるウィンドウには NULL (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_parent(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    match super::api::window_or_fail(win, env, at, hwnd, 0)? {
        Ok(_) => Ok(Reply::Return(0)),
        Err(reply) => Ok(reply),
    }
}

/// SetWindowLongA の GWL_STYLE: 今と同じ様式を書く (Windows 実機: 同じでも WM_STYLECHANGING と
/// WM_STYLECHANGED を送る)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 今と違う様式なら `End`
/// - 後: WM_STYLECHANGING と WM_STYLECHANGED (GWL_STYLE、前と後の様式) を送る列を始め、前の様式を返す @test(the_sdlwindow_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 列を始める途中で止まる
pub(super) fn set_style(win: &mut Windows, env: &mut Env<'_>, at: At, hwnd: Hwnd, value: u32) -> Result<Reply, End> {
    let old = win.user.window(hwnd.0).map_or(0, |window| window.style);
    if old != value {
        return Err(unsupported("SetWindowLongA", "今と違う様式の書き換え"));
    }
    let send = |message| Step::Send(Send { hwnd, message, wparam: Param::Value(GWL_STYLE), lparam: Param::Style([old, value]), check: Check::Nothing });
    seq::run(win, env, at.thread, vec![send(WM_STYLECHANGING), send(WM_STYLECHANGED)], Done::Value(old))
}
