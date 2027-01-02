//! ダイアログの普通の一覧 (LISTBOX) のメッセージ。状態と操作は [`sake_user32_core::listbox`]、値は Windows 実機
//! (guest/listplain.golden) で測った。
//!
//! - 項目を足す・消すと、溢れたら縦の棒を出し (枠を変える)、その場で描き直す。
//! - LB_ADDSTRING と LB_INSERTSTRING の最後のエラーは [`Standard::added`]。無い番号は ERROR_INVALID_INDEX (LB_SETCURSEL は変えない)。
//! - LB_DELETESTRING は、項目が残るなら消した項目を親に WM_DELETEITEM で知らせる。

mod draw;
mod input;
mod text;

use sake::end::End;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use sake::win::api::{TRUE, unsupported};
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use sake_user32_core::listbox::Standard;

use super::paint::repaint_steps;
use super::{Control, Kind};
use crate::cases::User32Case;
use crate::seq::{self, Done, Effect, Step};
use crate::{Hwnd, Role, User};

pub(super) use draw::draw;

const API: &str = "ControlProc";
/// LB_ERR。
const LB_ERR: u32 = u32::MAX;

/// 一覧 `hwnd` の状態。
///
/// # 契約
/// - 拒む: 一覧でないウィンドウは内部の不変条件の違反
/// - 後: その状態 @test(sake::guests listplain::the_default_host_matches_windows)
fn standard(user: &User, hwnd: Hwnd) -> Result<&Standard, End> {
    match user.window(hwnd.0).map(|_| user.roles.of(hwnd)) {
        Some(Role::Control(Control { kind: Kind::ListBox { state: found }, .. })) => Ok(found),
        Some(_) | None => Err(state("一覧のコントロールが無い")),
    }
}

/// 一覧 `hwnd` のフォント (0 は無い)。
///
/// # 契約
/// - 拒む: 一覧でないウィンドウは内部の不変条件の違反
/// - 後: 覚えたフォント @test(sake::guests listplain::the_default_host_matches_windows)
fn font(user: &User, hwnd: Hwnd) -> Result<u32, End> {
    super::paint::control(user, hwnd).map(|(_, control)| control.font)
}

/// 一覧 `hwnd` の状態を `change` で替える。
///
/// # 契約
/// - 拒む: 一覧でないウィンドウは内部の不変条件の違反
/// - 後: `change` を呼んだ状態と、その答え @test(sake::guests listplain::the_default_host_matches_windows)
fn change<T, F: FnOnce(&mut Standard) -> T>(user: &mut User, hwnd: Hwnd, change: F) -> Result<T, End> {
    match user.control_mut(hwnd) {
        Some(Control { kind: Kind::ListBox { state: found }, .. }) => Ok(change(found)),
        Some(_) | None => Err(state("一覧のコントロールが無い")),
    }
}

/// 一覧 `hwnd` のクライアントに入る行の数。
///
/// # 契約
/// - 拒む: 一覧でないウィンドウは内部の不変条件の違反
/// - 後: 行の数 @test(sake::guests listplain::the_default_host_matches_windows)
fn rows(user: &User, hwnd: Hwnd) -> Result<usize, End> {
    let height = user.window(hwnd.0).ok_or(state("一覧のウィンドウが無い"))?.client().size().height;
    Ok(standard(user, hwnd)?.rows(height))
}

/// 一覧 `hwnd` のフォーカスか選びが動いた後で、フォーカスのある見える一覧なら点線の印を出し始める。
///
/// # 契約
/// - 拒む: 一覧でないウィンドウは内部の不変条件の違反
/// - 後: 印を出すかの覚え @test(sake::guests listplain::the_default_host_matches_windows)
fn light(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(), End> {
    let user = ctx.dll();
    let window = user.window(hwnd.0).ok_or(state("一覧のウィンドウが無い"))?;
    let focused = user.queues.get(&window.thread).is_some_and(|queue| queue.focus.hwnd() == Some(hwnd));
    let seen = focused && user.windows.shown(hwnd);
    change(ctx.dll_mut(), hwnd, |found| found.light(seen))
}

/// 段 `steps` を動かして `value` を返す。
///
/// # 契約
/// - 拒む: 段の拒むもの
/// - 後: 段を始めて `value` @test(sake::guests listplain::the_default_host_matches_windows)
fn run(ctx: &mut Ctx<'_, '_, User>, steps: Vec<Step>, value: u32) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    seq::run(ctx, thread, steps, Done::Value(value))
}

/// 一覧 `hwnd` のメッセージ。
///
/// # 契約
/// - 拒む: 測っていないメッセージなら `End`
/// - 後: このファイルの頭の規則と [`text`]・[`input`] の答え。窓の置き直しと非クライアントのメッセージは DefWindowProcA と同じ @test(sake::guests listplain::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (message, wparam, lparam): (u32, u32, u32)) -> Result<Reply, End> {
    if let Some(reply) = text::message(ctx, hwnd, (message, wparam, lparam))? {
        return Ok(reply);
    }
    if let Some(reply) = input::message(ctx, hwnd, (message, wparam, lparam))? {
        return Ok(reply);
    }
    match message {
        super::WM_GETDLGCODE => standard(ctx.dll(), hwnd).map(|_| Reply::Return(0x0081)),
        super::WM_GETFONT => font(ctx.dll(), hwnd).map(Reply::Return),
        super::WM_DESTROY | super::WM_NCDESTROY | seq::WM_IME_SETCONTEXT => Ok(Reply::Return(0)),
        crate::retrieve::WM_PAINT => super::paint::paint_message(ctx, hwnd),
        crate::defproc::WM_ERASEBKGND => Ok(Reply::Return(TRUE)),
        crate::retrieve::WM_NCHITTEST
        | crate::retrieve::WM_SETCURSOR
        | crate::retrieve::WM_MOUSEACTIVATE
        | crate::defproc::WM_SHOWWINDOW
        | crate::input::WM_WINDOWPOSCHANGING
        | crate::input::WM_WINDOWPOSCHANGED
        | crate::api::WM_NCCALCSIZE
        | crate::api::WM_MOVE
        | crate::api::WM_SIZE
        | crate::api::WM_UAHDESTROYWINDOW
        | crate::derived::WM_QUERYUISTATE
        | super::WM_GETTEXT
        | super::WM_GETTEXTLENGTH => crate::defproc::def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam))),
        crate::defproc::WM_NCPAINT => draw::frame(ctx, hwnd).map(|()| Reply::Return(0)),
        crate::derived::WM_UPDATEUISTATE => {
            crate::defproc::def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam)))?;
            let steps = repaint_steps(ctx.dll(), hwnd)?;
            run(ctx, steps, 0)
        }
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}

/// 項目が変わった後で、縦の棒を出し入れして描き直す段。
///
/// # 契約
/// - 拒む: 枠を変えられなければ `End`
/// - 後: 溢れるかどうかと様式の WS_VSCROLL が違えば枠を変える段、見えていれば描き直す段 @test(sake::guests listplain::the_default_host_matches_windows)
fn refit(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let style = ctx.dll().window(hwnd.0).ok_or(state("一覧のウィンドウが無い"))?.style;
    let visible = rows(ctx.dll(), hwnd)?;
    let wanted = standard(ctx.dll(), hwnd)?.overflows(visible);
    let styled = sake_user32_core::listbox::with_bar(style, wanted);
    let mut steps = if styled == style { Vec::new() } else { crate::derived::edges::restyle_steps(ctx, hwnd, styled)? };
    if ctx.dll().windows.shown(hwnd) {
        steps.push(Step::Effect(Effect::Redraw { hwnd, erase: true }));
    }
    Ok(steps)
}
