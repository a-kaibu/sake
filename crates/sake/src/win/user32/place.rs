//! ウィンドウを置く関数: SetWindowPos・IsWindowVisible・IsZoomed・GetParent と、SetWindowLongA の様式の書き換え。
//!
//! Windows 実機の順 (guest/sdlwindow.golden、SDL 1.2 が SDL_SetVideoMode でウィンドウを見せる順):
//! 隠れた枠つきのウィンドウへの SetWindowPos(HWND_NOTOPMOST、SWP_NOMOVE | SWP_NOCOPYBITS |
//! SWP_SHOWWINDOW) は、WM_WINDOWPOSCHANGING、WM_GETMINMAXINFO、WM_NCCALCSIZE (wParam 1)、Z 順の
//! WM_WINDOWPOSCHANGING、活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE (0。前面にはしない)・WM_ACTIVATE・
//! フォーカス)、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED (既定の処理が WM_SIZE を送る) の順に
//! 送る。見せた後で、DWM の WM_DWMNCRENDERINGCHANGED が届く。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use super::input::{OTHER_APP_THREAD, SWP_ZORDER, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, deliver};
use super::input::api::OTHER_APP_WINDOW;
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::{Hwnd, Rect};
use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::Reply;

/// ウィンドウを置く関数。
pub static APIS: [Api; 4] = [
    api!(User32, "SetWindowPos", set_window_pos),
    api!(User32, "IsWindowVisible", is_window_visible),
    api!(User32, "IsZoomed", is_zoomed),
    api!(User32, "GetParent", get_parent),
];

/// HWND_NOTOPMOST。
const HWND_NOTOPMOST: u32 = (-2i32).cast_unsigned();
/// SWP_NOMOVE・SWP_SHOWWINDOW・SWP_NOCOPYBITS・SWP_NOZORDER・SWP_NOACTIVATE。
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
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
/// - 拒む: HWND_NOTOPMOST 以外の Z 順 (SWP_NOZORDER のとき `after` は読まれない)、SWP_NOMOVE・SWP_NOCOPYBITS・SWP_SHOWWINDOW 以外の組、見えるか枠の無いウィンドウ、他のアプリが前面か活性のウィンドウがあるときなら `End`。
///   SWP_NOZORDER の経路では SWP_NOMOVE・SWP_NOZORDER・SWP_NOACTIVATE 以外の組、見えるウィンドウなら `End`
/// - 後: 移す先の長方形 (今の左上と `cx`・`cy`) を覚え、大きさを変えて見せ、前面にせずに活性にする Windows と同じ順の列を始めて TRUE。見せた後の WM_DWMNCRENDERINGCHANGED をスレッドへ積む。
///   隠れたウィンドウへの SWP_NOMOVE・SWP_NOZORDER・SWP_NOACTIVATE は大きさだけを変えて TRUE — 別のスレッドのウィンドウでも動き、活性化も描画も無く、最後のエラーを変えない (membad プローブの xthread.setpos) @test(the_sdlwindow_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WM_DWMNCRENDERINGCHANGED を積んだ後で、移す先を覚えるか列を始める途中で止まる
/// - 順序: WM_DWMNCRENDERINGCHANGED を積んでから、移す先を覚えて列を始める
fn set_window_pos(ctx: &mut Ctx<'_, '_, User>, (hwnd, after, x, y, cx, cy, flags): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetWindowPos";
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    // 実機 (membad プローブの xthread.setpos): 別のスレッドの窓も動かせる。
    let _ = window.thread;
    // 置く列の骨格 — 大きさの計算 (WM_WINDOWPOSCHANGING・WM_GETMINMAXINFO・WM_NCCALCSIZE) と終わり
    // (WM_WINDOWPOSCHANGED) は共通で、間に見せるか活性化の段を挟むかは経路ごと。この領域は篩型を書いていない
    // (docs/flux-pending.txt) ので、分けるのは注釈の要らないクロージャにする。
    let step = |handle: Hwnd, message: u32, wparam: Param, lparam: Param, check: Check| -> Step { Step::Send(Send { hwnd: handle, message, wparam, lparam, check }) };
    let step_pos = |handle: Hwnd, message: u32, rect: [i32; 4], flags: u32| -> Step {
        step(handle, message, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after: OTHER_APP_WINDOW, rect, flags }), Check::Nothing)
    };
    let arrange = |ctx: &mut Ctx<'_, '_, User>, at: crate::win::api::At, hwnd: u32, origin: Rect, dims: [u32; 4], flags: u32, middle: Vec<Step>| -> Result<Reply, End> {
        let [x, y, cx, cy] = dims;
        let handle = Hwnd(hwnd);
        let target = Rect { left: origin.left, top: origin.top, right: origin.left.saturating_add(cx.cast_signed()), bottom: origin.top.saturating_add(cy.cast_signed()) };
        ctx.dll_mut().placing.insert(handle, target);
        let requested = [x, y, cx, cy].map(u32::cast_signed);
        let mut steps = vec![
            step_pos(handle, WM_WINDOWPOSCHANGING, requested, flags),
            step(handle, WM_GETMINMAXINFO, Param::Value(0), Param::MinMax(handle), Check::Track(handle)),
            step(handle, WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_CALC }, Check::CalcSize(handle)),
        ];
        steps.extend(middle);
        steps.extend([
            step(handle, WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_PLACED }, Check::Nothing),
            Step::Effect(Effect::Arranged),
        ]);
        seq::run(ctx, at.thread, steps, Done::Value(TRUE))
    };
    // 実機: SWP_NOZORDER のとき `after` は読まれない (membad プローブの xthread.setpos は
    // HWND_TOP (0) と SWP_NOMOVE|SWP_NOZORDER|SWP_NOACTIVATE で TRUE・エラー温存)。
    if flags & SWP_NOZORDER != 0 {
        if flags != SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE {
            return Err(unsupported(API, User32Case::OtherNozorderFlags));
        }
        if window.visible {
            return Err(unsupported(API, User32Case::VisibleNozorderMove));
        }
        return arrange(ctx, at, hwnd, window.window, [x, y, cx, cy], flags, Vec::new());
    }
    if after != HWND_NOTOPMOST {
        return Err(unsupported(API, User32Case::OtherZOrder));
    }
    if flags != SWP_NOMOVE | SWP_NOCOPYBITS | SWP_SHOWWINDOW {
        return Err(unsupported(API, User32Case::OtherSetWindowPosFlags));
    }
    if window.visible || window.window == window.client {
        return Err(unsupported(API, User32Case::VisibleOrFrameless));
    }
    if !ctx.dll().desktop.focused || ctx.dll().desktop.active.is_some() {
        return Err(unsupported(API, User32Case::ForegroundOrActiveElsewhere));
    }
    let handle = Hwnd(hwnd);
    let origin = window.window;
    let (user, core, env) = ctx.parts();
    deliver(user, core.process, env, handle, vec![Step::Send(Send::values(handle, WM_DWMNCRENDERINGCHANGED, 1, 0))])?;
    let middle = vec![
        Step::Effect(Effect::Show(handle)),
        step_pos(handle, WM_WINDOWPOSCHANGING, [0; 4], SWP_ZORDER),
        Step::Effect(Effect::ActivateBehind(handle)),
        step(handle, WM_ACTIVATEAPP, Param::Value(1), Param::Value(OTHER_APP_THREAD), Check::Nothing),
        step(handle, WM_NCACTIVATE, Param::Value(0), Param::Value(0), Check::Nothing),
        step(handle, WM_ACTIVATE, Param::Value(1), Param::Value(0), Check::Nothing),
        Step::FocusIfNone(handle),
        step(handle, WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
        step(handle, WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
    ];
    arrange(ctx, at, hwnd, origin, [x, y, cx, cy], flags, middle)
}

/// # 契約
/// - 拒む: 無いウィンドウなら `End`
/// - 後: 見えれば TRUE、隠れていれば FALSE
/// - 変える: なし
/// - 失敗: 何も変えない
fn is_window_visible(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd).ok_or(unsupported("IsWindowVisible", User32Case::MissingWindow))?;
    Ok(Reply::Return(u32::from(window.visible)))
}

/// # 契約
/// - 拒む: 無いウィンドウなら `End`
/// - 後: ウィンドウは最大化できない (WS_MAXIMIZE を持たない) ので FALSE
/// - 変える: なし
/// - 失敗: 何も変えない
fn is_zoomed(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    ctx.dll().window(hwnd).ok_or(unsupported("IsZoomed", User32Case::MissingWindow))?;
    Ok(Reply::Return(FALSE))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 親も持ち主も持つウィンドウは作れないので、あるウィンドウには NULL (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn get_parent(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    let _at = ctx.at();
    match super::api::window_or_fail(ctx, hwnd, 0)? {
        Ok(_) => Ok(Reply::Return(0)),
        Err(reply) => Ok(reply),
    }
}

/// SetWindowLongA の GWL_STYLE: 今と同じ様式を書く (Windows 実機: 同じでも WM_STYLECHANGING と
/// WM_STYLECHANGED を送る)。
///
/// # 契約
/// - 拒む: 今と違う様式なら `End`
/// - 後: WM_STYLECHANGING と WM_STYLECHANGED (GWL_STYLE、前と後の様式) を送る列を始め、前の様式を返す @test(the_sdlwindow_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
pub(super) fn set_style(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, value: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let old = ctx.dll().window(hwnd.0).map_or(0, |window| window.style);
    if old != value {
        return Err(unsupported("SetWindowLongA", User32Case::ChangeStyle));
    }
    let send = |message| Step::Send(Send { hwnd, message, wparam: Param::Value(GWL_STYLE), lparam: Param::Style([old, value]), check: Check::Nothing });
    seq::run(ctx, at.thread, vec![send(WM_STYLECHANGING), send(WM_STYLECHANGED)], Done::Value(old))
}
