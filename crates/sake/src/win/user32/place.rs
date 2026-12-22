//! ウィンドウを置く関数: SetWindowPos・MoveWindow・IsWindowVisible・IsZoomed・IsIconic・GetParent と、SetWindowLongA の様式の書き換え。
//!
//! Windows 実機の順 (guest/sdlwindow.golden、SDL 1.2 が SDL_SetVideoMode でウィンドウを見せる順):
//! 隠れた枠つきのウィンドウへの SetWindowPos(HWND_NOTOPMOST、SWP_NOMOVE | SWP_NOCOPYBITS |
//! SWP_SHOWWINDOW) は、WM_WINDOWPOSCHANGING (既定の処理が WM_GETMINMAXINFO を送る)、WM_NCCALCSIZE (wParam 1)、Z 順の
//! WM_WINDOWPOSCHANGING、活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE (0。前面にはしない)・WM_ACTIVATE・
//! フォーカス)、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED (既定の処理が WM_SIZE を送る) の順に
//! 送る。DWM の WM_DWMNCRENDERINGCHANGED は作ったときに投函してある。
//!
//! 隠れた枠つきの重なるウィンドウへの MoveWindow (e155 の体験版。guest/movewin.golden) は、WM_WINDOWPOSCHANGING
//! (SWP_NOZORDER | SWP_NOACTIVATE。既定の処理が WM_GETMINMAXINFO を送る) を送り、長方形が変わらなければそれで終える。
//! 変われば WM_NCCALCSIZE (wParam 1。WINDOWPOS の旗は WM_WINDOWPOSCHANGED の旗に SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE を
//! 足したもの)、WM_WINDOWPOSCHANGED (隠れているので SWP_NOREDRAW を足す。既定の処理が WM_MOVE と WM_SIZE を送る) を送り、
//! まだ題名の欄のアイコンを尋ねていないウィンドウなら尋ねる ([`super::caption::ask_icons`])。
//!
//! 隠れたウィンドウの枠を変える SetWindowPos (SWP_FRAMECHANGED。113f の体験版。guest/sysmenuthick.golden) は SetMenu・
//! DrawMenuBar と同じ列 ([`crate::win::user32::menu::set`]) を、渡した旗と他のアプリのウィンドウの後ろの窓で送る ([`frame_request`])。

pub(in crate::win::user32) mod hidden;

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use super::input::{OTHER_APP_THREAD, SWP_ZORDER, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::input::api::OTHER_APP_WINDOW;
use super::frame::WS_CLIPSIBLINGS;
use super::menu::set::{Reframe, SWP_FRAME};
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::{Hwnd, Rect};
use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;

#[cfg(kani)]
mod proofs;

/// ウィンドウを置く関数。
pub static APIS: [Api; 6] = [
    api!(User32, "SetWindowPos", set_window_pos),
    api!(User32, "MoveWindow", move_window),
    api!(User32, "IsWindowVisible", is_window_visible),
    api!(User32, "IsZoomed", is_zoomed),
    api!(User32, "IsIconic", is_iconic),
    api!(User32, "GetParent", get_parent),
];

/// WS_EX_TOPMOST。
pub(in crate::win::user32) const WS_EX_TOPMOST: u32 = 0x0000_0008;
/// HWND_TOPMOST。
const HWND_TOPMOST: u32 = (-1i32).cast_unsigned();
/// 位置も大きさも活性も変えない旗 (SWP_NOSIZE・SWP_NOMOVE・SWP_NOACTIVATE)。
const SWP_ORDER_ONLY: u32 = 0x0013;
/// HWND_NOTOPMOST。
pub(super) const HWND_NOTOPMOST: u32 = (-2i32).cast_unsigned();
/// HWND_TOP。
const HWND_TOP: u32 = 0;
/// HWND_BOTTOM。
const HWND_BOTTOM: u32 = 1;
/// 枠を変える SetWindowPos の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_FRAMECHANGED)。
const REFRAME: u32 = 0x0033;
/// 持ち主の Z 順を変えない枠を変える SetWindowPos の旗 (REFRAME | SWP_NOOWNERZORDER)。
const REFRAME_KEEP_OWNER: u32 = REFRAME | 0x0200;
/// SWP_NOSIZE・SWP_NOZORDER・SWP_NOREDRAW。
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOREDRAW: u32 = 0x0008;
/// 枠を変える SetWindowPos の WM_NCCALCSIZE の WINDOWPOS の旗: WM_WINDOWPOSCHANGED の旗に SWP_NOCLIENTSIZE と
/// SWP_NOCLIENTMOVE を足したもの (Windows 実機 guest/sysmenuthick.golden の pos_flags)。
const CALC_NOTOPMOST: u32 = REFRAME_KEEP_OWNER | SWP_NOZORDER | SWP_NOREDRAW | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;
const CALC_TOP: u32 = REFRAME | SWP_NOREDRAW | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;
/// 隠れたウィンドウの Z 順の WM_WINDOWPOSCHANGED の旗 (Windows 実機 guest/dxmenu.golden の move)。
const SWP_ZORDER_HIDDEN: u32 = super::input::SWP_ZORDER_CHANGED | SWP_NOREDRAW;
/// SWP_NOMOVE・SWP_SHOWWINDOW・SWP_NOCOPYBITS。
const SWP_NOMOVE: u32 = 0x0002;
const SWP_SHOWWINDOW: u32 = 0x0040;
const SWP_NOCOPYBITS: u32 = 0x0100;
/// SWP_NOSIZE | SWP_SHOWWINDOW (DXUT がウィンドウを見せる旗)。
const SHOW_KEEP_SIZE: u32 = SWP_NOSIZE | SWP_SHOWWINDOW;
/// 左上も大きさも変えずに見せた WM_WINDOWPOSCHANGED の旗 (guest/dxutwin.golden の show)。
const SHOWN_IN_PLACE: u32 = 0x1000_0000 | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE | SHOW_KEEP_SIZE | SWP_NOMOVE;
/// WM_NCCALCSIZE の WINDOWPOS の flags (SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE が付く。Windows 実機)。
const SWP_CALC: u32 = 0x0000_1942;
/// WM_WINDOWPOSCHANGED の flags (Windows 実機)。
const SWP_PLACED: u32 = 0x1000_1142;
/// WM_NCCALCSIZE・WM_NCPAINT・WM_ERASEBKGND。
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCPAINT: u32 = 0x0085;
const WM_ERASEBKGND: u32 = 0x0014;
/// WM_STYLECHANGING・WM_STYLECHANGED。
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;

/// SetWindowPos の後ろの窓 `after` と旗 `flags` が、Windows 実機で測った枠を変える形 (113f の体験版がシステムメニューに
/// 項目を足した後に呼ぶもの。guest/sysmenuthick.golden) なら、その列の形。
///
/// # 契約
/// - 拒む: 下の三つの形の他は `None` (測っていない旗か後ろの窓。SetWindowPos の他の形の扱いに回る)
/// - 後: HWND_NOTOPMOST か HWND_TOP と SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_NOOWNERZORDER (0x233) は、
///   後ろの窓を他のアプリのウィンドウにし、WM_WINDOWPOSCHANGED に SWP_NOZORDER と SWP_NOREDRAW を足す (最後のエラーは
///   変えない)。HWND_TOP と SWP_NOOWNERZORDER の無い 0x33 は、初めに最後のエラーを 0 にし、後ろの窓を他のアプリの
///   ウィンドウにし、WM_WINDOWPOSCHANGED に SWP_NOREDRAW を足す。どちらも WM_NCCALCSIZE の WINDOWPOS の旗は WM_WINDOWPOSCHANGED の旗に SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE を足したもの。SWP_NOZORDER つきの 0x37 は、HWND_TOP・HWND_BOTTOM・HWND_TOPMOST・HWND_NOTOPMOST のどれでも、後ろの窓を渡した値のままにした SetMenu と同じ形 (最後のエラーも最前面の様式も変えない) @test(sake::guests sysmenuthick::the_default_host_matches_windows) @test(sake::guests ownedpop::the_default_host_matches_windows) @test(sake::guests swpnoz::the_default_host_matches_windows) @kani(user_frame_request)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<Reframe>)]
pub(in crate::win::user32) const fn frame_request(after: u32, flags: u32) -> Option<Reframe> {
    match (after, flags) {
        (HWND_NOTOPMOST | HWND_TOP, REFRAME_KEEP_OWNER) => Some(Reframe { requested: flags, after: OTHER_APP_WINDOW, calc: CALC_NOTOPMOST, placed: flags | SWP_NOZORDER | SWP_NOREDRAW, cleared: false }),
        (HWND_TOP, REFRAME) => Some(Reframe { requested: flags, after: OTHER_APP_WINDOW, calc: CALC_TOP, placed: flags | SWP_NOREDRAW, cleared: true }),
        (HWND_TOP | HWND_BOTTOM | HWND_TOPMOST | HWND_NOTOPMOST, SWP_FRAME) => Some(Reframe::unordered(after)),
        _ => None,
    }
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウの [`super::across::set_window_pos`] の拒むもの、(見えない親の同じ親のコントロール同士の重ね順と枠を変える組の他の) HWND_NOTOPMOST 以外の Z 順、SWP_NOMOVE・SWP_NOCOPYBITS・SWP_SHOWWINDOW 以外の組、見えるか枠の無いウィンドウ、他のアプリが前面か活性のウィンドウがあるときなら `End`
/// - 後: 見えない親のコントロールを同じ親のコントロールの次に置く SWP_NOSIZE | SWP_NOMOVE | SWP_NOOWNERZORDER は何も送らずに重ね順だけを替えて TRUE (guest/richedit.golden の order)。他は移す先の長方形 (今の左上と `cx`・`cy`) を覚え、大きさを変えて見せ、前面にせずに活性にする Windows と同じ順の列を始めて TRUE @test(the_sdlwindow_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn set_window_pos(ctx: &mut Ctx<'_, '_, User>, (hwnd, after, x, y, cx, cy, flags): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetWindowPos";
    let thread = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?.thread;
    if thread != at.thread {
        return super::across::set_window_pos(ctx, thread, Hwnd(hwnd), after, [x, y, cx, cy].map(u32::cast_signed), flags);
    }
    // 見えないダイアログの中のコントロールの重ね順だけを替える (Windows 実機 guest/richedit.golden の order)。
    if flags == super::control::order::REORDER_FLAGS
        && let (Some(control), Some(sibling)) = (super::control::own_control(ctx.dll(), Hwnd(hwnd)), super::control::own_control(ctx.dll(), Hwnd(after)))
        && let Some(parent) = super::control::order::reorderable(ctx.dll(), control, sibling)
    {
        super::control::order::reorder(ctx, parent, control, sibling)?;
        return Ok(Reply::Return(TRUE));
    }
    if let super::Family::Child { parent, .. } = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?.family {
        return super::child::arrange::arrange(ctx, Hwnd(hwnd), parent, [after, x, y, cx, cy, flags]);
    }
    if let Some(request) = frame_request(after, flags) {
        return super::menu::set::reframe(ctx, API, hwnd, request);
    }
    if (flags == SWP_NOZORDER | SWP_NOSIZE || after == HWND_TOP && flags == SWP_NOSIZE) && matches!(ctx.dll().window(hwnd).map(|window| &window.role), Some(super::Role::Dialog(_))) {
        return move_dialog(ctx, Hwnd(hwnd), [x, y, cx, cy].map(u32::cast_signed), flags);
    }
    // 題名の欄とメニューの行のあるポップアップ (体験版 4025) と、重なるウィンドウ (DXUT) は、送る列が違う。
    if (after, flags) == (HWND_NOTOPMOST, 0) && ctx.dll().window(hwnd).is_some_and(|window| window.style & super::frame::WS_POPUP != 0) {
        return hidden::replace(ctx, Hwnd(hwnd), [x, y, cx, cy].map(u32::cast_signed));
    }
    if flags == SWP_NOZORDER {
        return move_shown(ctx, Hwnd(hwnd), [x, y, cx, cy].map(u32::cast_signed));
    }
    if after == HWND_TOPMOST && flags == SWP_ORDER_ONLY {
        return make_topmost(ctx, Hwnd(hwnd));
    }
    if flags == MOVE_FLAGS && after == HWND_TOP {
        let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
        move_window_case(window.visible, window.style, true).map_err(|case| unsupported(API, case))?;
        return move_hidden(ctx, Hwnd(hwnd), [x, y, cx, cy].map(u32::cast_signed));
    }
    if flags == super::destroy::SWP_HIDE {
        return hide(ctx, Hwnd(hwnd));
    }
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if after != HWND_NOTOPMOST {
        return Err(unsupported(API, User32Case::OtherZOrder));
    }
    if let Some(shape) = hidden_shape(flags) {
        return place_hidden(ctx, Hwnd(hwnd), [x, y, cx, cy].map(u32::cast_signed), shape);
    }
    if flags != SWP_NOMOVE | SWP_NOCOPYBITS | SWP_SHOWWINDOW {
        return Err(unsupported(API, User32Case::OtherSetWindowPosFlags));
    }
    if window.visible || window.window == window.client {
        return Err(unsupported(API, User32Case::VisibleOrFrameless));
    }
    if !ctx.dll().desktop.activation.other_app_front() {
        return Err(unsupported(API, User32Case::ForegroundOrActiveElsewhere));
    }
    let handle = Hwnd(hwnd);
    let origin = window.window;
    let target = Rect { left: origin.left, top: origin.top, right: origin.left.saturating_add(cx.cast_signed()), bottom: origin.top.saturating_add(cy.cast_signed()) };
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| sending(handle, message, wparam, lparam, check);
    let mut steps = vec![
        changing(handle, [x, y, cx, cy].map(u32::cast_signed), flags),
        send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_CALC }, Check::CalcSize(handle)),
        Step::Effect(Effect::Show(handle)),
    ];
    steps.extend(activation_behind(handle));
    steps.extend([
        send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
        send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_PLACED }, Check::Nothing),
        Step::Effect(Effect::Arranged),
    ]);
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// 見えるダイアログ `handle` を、活性も位置も替えずに常に手前 (WS_EX_TOPMOST) にする (SetWindowPos の HWND_TOPMOST と
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE)。
///
/// Windows 実機 (guest/dxclick.golden の topmost): WM_WINDOWPOSCHANGING と WM_WINDOWPOSCHANGED だけを送る。
///
/// # 契約
/// - 拒む: 見えるダイアログでないか、もう WS_EX_TOPMOST なら `End`
/// - 後: 一番前へ出し、WS_EX_TOPMOST を立てて TRUE。最後のエラーは 0 @test(sake::guests dxclick::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
fn make_topmost(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let thread = ctx.at().thread;
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if !window.visible || !matches!(window.role, super::Role::Dialog(_)) || window.ex_style & WS_EX_TOPMOST != 0 {
        return Err(unsupported(API, User32Case::OtherZOrder));
    }
    let value = window.ex_style | WS_EX_TOPMOST;
    ctx.set_last_error(WinError::SUCCESS)?;
    let send = |message, lparam| Step::Send(Send { hwnd: handle, message, wparam: Param::Value(0), lparam, check: Check::Nothing });
    let steps = vec![
        send(WM_WINDOWPOSCHANGING, Param::Pos(WindowPos { hwnd: handle, after: HWND_TOPMOST, rect: [0; 4], flags: SWP_ORDER_ONLY })),
        Step::Effect(Effect::ExStyle { hwnd: handle, value }),
        Step::Effect(Effect::Raise(handle)),
        send(WM_WINDOWPOSCHANGED, Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_ORDER_ONLY | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE }),
        Step::Effect(Effect::Arranged),
    ];
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 隠れたダイアログ `handle` を `rect` の左上へ動かして活性にする (SetWindowPos の旗 `flags`: SWP_NOSIZE | SWP_NOZORDER か、HWND_TOP と SWP_NOSIZE。WM_INITDIALOG の中)。
///
/// Windows 実機 (guest/dxmenu.golden と guest/dxmenuja.golden の move): WM_WINDOWPOSCHANGING (渡した値) と、Z 順の WM_WINDOWPOSCHANGING、
/// SWP_NOZORDER なら Z 順の WM_WINDOWPOSCHANGED (もう動いた後の位置。Z 順も変える HWND_TOP では送らず、代わりに初めと終わりの
/// 後ろの窓が NULL ではなく他のアプリのウィンドウ)、前面にしない活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE (0)・WM_ACTIVATE・フォーカス) の後、
/// WM_WINDOWPOSCHANGED (既定の処理が WM_MOVE を送る) を送る。最後のエラーは 0 になる。
///
/// # 契約
/// - 拒む: 見えるダイアログ、同じ位置、他のアプリが前面か活性のウィンドウがあるときなら `End`
/// - 後: 上の列を始めて TRUE @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: 長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4], u32) -> Result<Reply, End>)]
fn move_dialog(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, rect: [i32; 4], flags: u32) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let at = ctx.at();
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let [left, top, _, _] = rect;
    let current = window.window;
    if window.visible || (current.left, current.top) == (left, top) {
        return Err(unsupported(API, User32Case::VisibleOrFrameless));
    }
    if !ctx.dll().desktop.activation.focused() || ctx.dll().desktop.activation.active().is_some() {
        return Err(unsupported(API, User32Case::ForegroundOrActiveElsewhere));
    }
    let [_, _, width, height] = seq::position(current);
    ctx.set_last_error(WinError::SUCCESS)?;
    ctx.dll_mut().placing.insert(handle, Rect { left, top, right: left.wrapping_add(width), bottom: top.wrapping_add(height) });
    let send = |message, wparam, lparam| Step::Send(Send { hwnd: handle, message, wparam, lparam, check: Check::Nothing });
    let keeps_order = flags & SWP_NOZORDER != 0;
    let after = if keeps_order { HWND_TOP } else { OTHER_APP_WINDOW };
    let ordered = keeps_order.then(|| send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_ZORDER_HIDDEN }));
    let mut steps = vec![
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after, rect, flags })),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after: OTHER_APP_WINDOW, rect: [0; 4], flags: SWP_ZORDER })),
        Step::Effect(Effect::ActivateBehind(handle)),
        Step::Effect(Effect::Move(handle)),
    ];
    steps.extend(ordered);
    steps.extend([
        send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(OTHER_APP_THREAD)),
        send(WM_NCACTIVATE, Param::Value(0), Param::Value(0)),
        send(WM_ACTIVATE, Param::Value(1), Param::Value(0)),
        Step::FocusIfNone(handle),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after, flags: flags | SWP_NOREDRAW | seq::SWP_NOCLIENTSIZE }),
    ]);
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// 隠れた重なるウィンドウへの SetWindowPos(HWND_NOTOPMOST) の形 (DXUT。Windows 実機 guest/dxutwin.golden の move と show)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum HiddenPlace {
    /// 旗 0: 置いて活性にする (隠れたまま)。
    Activated,
    /// SWP_NOSIZE | SWP_SHOWWINDOW: 活性のウィンドウを見せる。
    Shown,
}

/// SetWindowPos(HWND_NOTOPMOST) の旗の、隠れた重なるウィンドウに測った形。
///
/// # 契約
/// - 拒む: 旗 0 と SWP_NOSIZE | SWP_SHOWWINDOW でなければ `None`
/// - 後: その旗の形 @kani(user_hidden_shape)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[flux_rs::sig(fn(u32) -> Option<HiddenPlace>)]
pub(in crate::win::user32) const fn hidden_shape(flags: u32) -> Option<HiddenPlace> {
    match flags {
        0 => Some(HiddenPlace::Activated),
        SHOW_KEEP_SIZE => Some(HiddenPlace::Shown),
        _ => None,
    }
}

/// ウィンドウ `hwnd` へ送る段。
///
/// # 契約
/// - 後: メッセージと引数と答えの見方をそのまま持つ段 @test(sake::guests swpmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: メッセージの番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, u32, Param, Param, Check) -> Step)]
const fn sending(hwnd: Hwnd, message: u32, wparam: Param, lparam: Param, check: Check) -> Step {
    Step::Send(Send { hwnd, message, wparam, lparam, check })
}

/// WM_WINDOWPOSCHANGING を送る段。
///
/// # 契約
/// - 後: WINDOWPOS の値をそのまま渡す段 @test(sake::guests swpmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, u32, [i32; 4], u32) -> Step)]
const fn positioning(hwnd: Hwnd, after: u32, rect: [i32; 4], flags: u32) -> Step {
    sending(hwnd, WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd, after, rect, flags }), Check::Nothing)
}

/// 左上と大きさ `rect` の長方形。
///
/// # 契約
/// - 後: 右と下は左と上に幅と高さを足した値 (32 ビットで回る) @test(sake::guests swpmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (回る足し算)
#[flux_rs::spec(fn([i32; 4]) -> Rect)]
const fn spanned([left, top, cx, cy]: [i32; 4]) -> Rect {
    Rect { left, top, right: left.wrapping_add(cx), bottom: top.wrapping_add(cy) }
}

/// 隠れた重なるウィンドウを、今と同じ左上 (旗 0 なら同じ大きさ) へ置いて活性にするか、活性のウィンドウを見せる。
///
/// Windows 実機 (guest/dxutwin.golden): 初めに最後のエラーを 0 にする。旗 0 は WM_WINDOWPOSCHANGING (渡した値、既定の処理が
/// WM_GETMINMAXINFO を送る) の後、Z 順の WM_WINDOWPOSCHANGING と、前面にしない活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE (0)・
/// WM_ACTIVATE・フォーカス) だけを送り、WM_WINDOWPOSCHANGED は送らない。SWP_NOSIZE | SWP_SHOWWINDOW は WM_WINDOWPOSCHANGING・
/// WM_NCPAINT・WM_ERASEBKGND・WM_WINDOWPOSCHANGED を送る。
///
/// # 契約
/// - 拒む: 見えるか題名の欄の無いか重なるウィンドウでない、左上か (旗 0 で) 大きさが変わる、旗 0 で他のアプリが前面か活性のウィンドウがある、見せるのに活性でないなら `Unsupported`
/// - 後: 上の列を始めて TRUE @test(sake::guests dxutwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4], HiddenPlace) -> Result<Reply, End>)]
fn place_hidden(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, rect: [i32; 4], shape: HiddenPlace) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let at = ctx.at();
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if window.visible || window.style & super::frame::WS_CAPTION != super::frame::WS_CAPTION || window.style & (super::frame::WS_POPUP | WS_CHILD) != 0 {
        return Err(unsupported(API, User32Case::VisibleOrFrameless));
    }
    let [left, top, _, _] = rect;
    let current = window.window;
    let target = match shape {
        HiddenPlace::Activated => spanned(rect),
        HiddenPlace::Shown => Rect { left, top, ..current },
    };
    let grows = target != current;
    if (left, top) != (current.left, current.top) || grows && shape == HiddenPlace::Shown {
        return Err(unsupported(API, User32Case::HiddenPlaceMoves));
    }
    let desktop = &ctx.dll().desktop;
    let ready = match shape {
        HiddenPlace::Activated => desktop.activation.focused() && desktop.activation.active().is_none(),
        HiddenPlace::Shown => desktop.activation.active() == Some(handle),
    };
    if !ready {
        return Err(unsupported(API, User32Case::ForegroundOrActiveElsewhere));
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| sending(handle, message, wparam, lparam, check);
    let mut steps = vec![changing(handle, rect, if shape == HiddenPlace::Shown { SHOW_KEEP_SIZE } else { 0 })];
    if !grows {
        steps.push(Step::Effect(Effect::Unplace(handle)));
    }
    match shape {
        HiddenPlace::Activated => {
            if grows {
                steps.push(send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: OTHER_APP_WINDOW, flags: 0 }, Check::CalcSize(handle)));
            }
            steps.extend(activation_behind(handle));
            if grows {
                steps.push(send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_NOMOVE | SWP_NOREDRAW | seq::SWP_NOCLIENTMOVE }, Check::Nothing));
            }
        }
        HiddenPlace::Shown => steps.extend([
            Step::Effect(Effect::Show(handle)),
            send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
            send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
            send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SHOWN_IN_PLACE }, Check::Nothing),
            Step::Effect(Effect::Arranged),
        ]),
    }
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// 後ろの窓を他のアプリのウィンドウにした WM_WINDOWPOSCHANGING (`rect` は左、上、幅、高さ) の段。
///
/// # 契約
/// - 拒む: なし
/// - 後: `handle` への段 @test(sake::guests swpmenu::the_default_host_matches_windows) @test(sake::guests sdlwindow::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形と旗はどの値でも (段に写すだけ)
#[flux_rs::spec(fn(Hwnd, [i32; 4], u32) -> Step)]
const fn changing(handle: Hwnd, rect: [i32; 4], flags: u32) -> Step {
    positioning(handle, OTHER_APP_WINDOW, rect, flags)
}

/// `handle` を、他のアプリを前面に残したまま活性にする段: Z 順の WM_WINDOWPOSCHANGING と、WM_ACTIVATEAPP・WM_NCACTIVATE (0)・
/// WM_ACTIVATE・フォーカス。
///
/// # 契約
/// - 拒む: なし
/// - 後: 上の順の段 @test(sake::guests swpmenu::the_default_host_matches_windows) @test(sake::guests sdlwindow::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (段に写すだけ)
#[flux_rs::spec(fn(Hwnd) -> [Step; 6])]
fn activation_behind(handle: Hwnd) -> [Step; 6] {
    let send = |message, wparam, lparam| Step::Send(Send { hwnd: handle, message, wparam, lparam, check: Check::Nothing });
    [
        changing(handle, [0; 4], SWP_ZORDER),
        Step::Effect(Effect::ActivateBehind(handle)),
        send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(OTHER_APP_THREAD)),
        send(WM_NCACTIVATE, Param::Value(0), Param::Value(0)),
        send(WM_ACTIVATE, Param::Value(1), Param::Value(0)),
        Step::FocusIfNone(handle),
    ]
}

/// SetWindowPos の SWP_NOZORDER で動かせると測ったウィンドウか: 見えて活性の (`presence`)、題名の欄がありメニューの
/// 無い (`menu` が偽) ポップアップを、クライアントの大きさが 0 の (`client_empty`) まま初めて置く形と、置いた後に今の
/// 長方形と同じ長方形 (`unchanged`) へもう一度置く形 (体験版 f5b8。Windows 実機 guest/swpmove.golden の pos・pos2・pos3)。
///
/// # 契約
/// - 拒む: 隠れた、題名の欄の無いかポップアップでないかメニューのある、長方形を変えるのにクライアントの大きさが 0 でない、同じ長方形なのにクライアントの大きさが 0、活性でないなら、その場合 @kani(user_shown_move_case)
/// - 後: 測った形なら同じ長方形か新しく置くか
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(Presence, u32, bool, bool, bool) -> Result<ShownMove, User32Case>)]
pub(in crate::win::user32) const fn shown_move_case(presence: Presence, style: u32, menu: bool, client_empty: bool, unchanged: bool) -> Result<ShownMove, User32Case> {
    if matches!(presence, Presence::Hidden) {
        return Err(User32Case::PosMoveHidden);
    }
    if style & super::frame::WS_CAPTION != super::frame::WS_CAPTION || style & (super::frame::WS_POPUP | WS_CHILD) != super::frame::WS_POPUP || menu {
        return Err(User32Case::PosMoveOtherStyle);
    }
    match (unchanged, client_empty) {
        (false, false) => return Err(User32Case::PosMoveDrawnClient),
        (true, true) => return Err(User32Case::PosSameEmptyClient),
        (false, true) | (true, false) => {}
    }
    if matches!(presence, Presence::Inactive) {
        return Err(User32Case::PosMoveInactive);
    }
    Ok(if unchanged { ShownMove::Same } else { ShownMove::Placed })
}

/// SetWindowPos の SWP_NOZORDER で見えるポップアップを動かす形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum ShownMove {
    /// 今の長方形と同じ: WM_WINDOWPOSCHANGING だけを送り、最後のエラーは変えない。
    Same,
    /// 新しい長方形に置く。
    Placed,
}

/// ウィンドウが見えるか、見えて活性か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Presence {
    /// 隠れている。
    Hidden,
    /// 見えるが活性でない。
    Inactive,
    /// 見えて活性。
    Active,
}

/// SetWindowPos(ウィンドウ, 後ろの窓は見ない, x, y, cx, cy, SWP_NOZORDER) で見えるポップアップを `rect` (左、上、幅、高さ) に置く。
///
/// Windows 実機 (guest/swpmove.golden): WM_WINDOWPOSCHANGING (渡した値、旗 SWP_NOZORDER、後ろの窓 NULL)、WM_NCCALCSIZE
/// (wParam 1、最初の長方形は新しい長方形)、WM_NCPAINT (1)、WM_ERASEBKGND、WM_WINDOWPOSCHANGED (同じ値。既定の処理が WM_MOVE と
/// WM_SIZE を送る) の順に送り、クライアントの全体が更新の領域に残って (WM_PAINT が来る) TRUE、最後のエラーは送り終えてから 0。
/// 今の長方形と同じ長方形なら WM_WINDOWPOSCHANGING (同じ値) だけを送って TRUE、最後のエラーは変えない (pos2・pos3)。
///
/// # 契約
/// - 拒む: [`shown_move_case`] の拒む形、ポップアップでも長方形を変える WM_GETMINMAXINFO の範囲の形なら `End`
/// - 後: 移す先を覚えて上の列を始め、TRUE。同じ長方形なら WM_WINDOWPOSCHANGING の後に移す先を忘れる @test(sake::guests swpmove::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4]) -> Result<Reply, End>)]
fn move_shown(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, rect: [i32; 4]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let at = ctx.at();
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let (width, height) = window.client.size();
    let presence = match (window.visible, ctx.dll().desktop.activation.active() == Some(handle)) {
        (false, _) => Presence::Hidden,
        (true, false) => Presence::Inactive,
        (true, true) => Presence::Active,
    };
    let target = spanned(rect);
    let shape = shown_move_case(presence, window.style, window.menu.is_some(), width == 0 || height == 0, target == window.window).map_err(|case| unsupported(API, case))?;
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| sending(handle, message, wparam, lparam, check);
    let changing = positioning(handle, HWND_TOP, rect, SWP_NOZORDER);
    if matches!(shape, ShownMove::Same) {
        return seq::run(ctx, at.thread, vec![changing, Step::Effect(Effect::Unplace(handle))], Done::Value(TRUE));
    }
    let steps = vec![
        changing,
        send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: HWND_TOP, flags: SWP_NOZORDER }, Check::CalcSize(handle)),
        Step::Effect(Effect::Invalidate(handle)),
        send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
        send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: HWND_TOP, flags: SWP_NOZORDER }, Check::Nothing),
        Step::Succeed,
    ];
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// WS_CHILD。
pub(super) const WS_CHILD: u32 = 0x4000_0000;
/// 隠れたウィンドウを動かす WM_WINDOWPOSCHANGING の旗 (SWP_NOZORDER | SWP_NOACTIVATE。Windows 実機 guest/movewin.golden)。
const MOVE_FLAGS: u32 = SWP_NOZORDER | 0x0010;
/// 隠れたウィンドウを動かした WM_WINDOWPOSCHANGED の旗 (MOVE_FLAGS に SWP_NOREDRAW)。
const MOVED_HIDDEN: u32 = MOVE_FLAGS | SWP_NOREDRAW;
/// 隠れたウィンドウを動かす WM_NCCALCSIZE の WINDOWPOS の旗 (MOVED_HIDDEN に SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE)。
const MOVE_CALC: u32 = MOVED_HIDDEN | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;

/// MoveWindow で動かせると測ったウィンドウか: 隠れた、題名の欄があり親の無いウィンドウ (重なるものと、大きさを変える枠の無いポップアップ。guest/wizpop.golden) を、描き直しを求めて
/// (`repaint` が真) 動かす形。
///
/// # 契約
/// - 拒む: 見える、題名の欄が無い、子か大きさを変える枠のあるポップアップ、描き直しを求めないなら、その場合 @kani(user_move_window_case)
/// - 後: 測った形なら `Ok(())`
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(bool, u32, bool) -> Result<(), User32Case>)]
pub(in crate::win::user32) const fn move_window_case(visible: bool, style: u32, repaint: bool) -> Result<(), User32Case> {
    if visible {
        return Err(User32Case::MoveVisibleWindow);
    }
    let sized_popup = style & super::frame::WS_POPUP != 0 && style & super::frame::WS_THICKFRAME != 0;
    if style & super::frame::WS_CAPTION != super::frame::WS_CAPTION || style & WS_CHILD != 0 || sized_popup {
        return Err(User32Case::MoveOtherStyle);
    }
    if !repaint {
        return Err(User32Case::MoveWithoutRepaint);
    }
    Ok(())
}

/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでない、[`move_window_case`] の拒む形なら `End`
/// - 後: 隠れたウィンドウを動かす列 ([`move_hidden`]) を始めて TRUE (Windows 実機 guest/movewin.golden) @test(sake::guests movewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn move_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, x, y, cx, cy, repaint): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "MoveWindow";
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if window.thread != at.thread {
        return Err(unsupported(API, User32Case::OtherThreadsWindow));
    }
    if let super::Family::Child { parent, .. } = window.family {
        if repaint == 0 {
            return Err(unsupported(API, User32Case::ChildWindowPos));
        }
        return super::child::arrange::arrange(ctx, Hwnd(hwnd), parent, [HWND_TOP, x, y, cx, cy, super::child::arrange::PLACE_FLAGS]);
    }
    move_window_case(window.visible, window.style, repaint != 0).map_err(|case| unsupported(API, case))?;
    move_hidden(ctx, Hwnd(hwnd), [x, y, cx, cy].map(u32::cast_signed))
}

/// 隠れたウィンドウを `rect` (左、上、幅、高さ) に置く列を始める (MoveWindow と、SetWindowPos の SWP_NOZORDER | SWP_NOACTIVATE)。
///
/// # 契約
/// - 前: [`move_window_case`] が通ったウィンドウ
/// - 拒む: 列を処理できなければ `End`
/// - 後: 移す先の長方形を覚えて WM_WINDOWPOSCHANGING (既定の処理が WM_GETMINMAXINFO の範囲に収める) を送り、続きを [`moved_steps`] で決めて TRUE。最後のエラーはアイコンを尋ねる段の他は変えない @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests scrollbars::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4]) -> Result<Reply, End>)]
fn move_hidden(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, rect: [i32; 4]) -> Result<Reply, End> {
    let at = ctx.at();
    let [left, top, width, height] = rect;
    ctx.dll_mut().placing.insert(hwnd, Rect { left, top, right: left.wrapping_add(width), bottom: top.wrapping_add(height) });
    let changing = Send { hwnd, message: WM_WINDOWPOSCHANGING, wparam: Param::Value(0), lparam: Param::Pos(WindowPos { hwnd, after: HWND_TOP, rect, flags: MOVE_FLAGS }), check: Check::Nothing };
    seq::run(ctx, at.thread, vec![Step::Send(changing), Step::MoveHidden(hwnd)], Done::Value(TRUE))
}

/// 隠れたウィンドウを長方形 `now` から `target` へ動かす WM_WINDOWPOSCHANGED に、[`MOVED_HIDDEN`] へ足す旗。
///
/// # 契約
/// - 拒む: 同じ長方形なら `None`
/// - 後: 位置も大きさも変われば 0、大きさだけなら SWP_NOMOVE | SWP_NOCLIENTMOVE (guest/wizform.golden の 0x101E)、位置だけなら SWP_NOSIZE | SWP_NOCLIENTSIZE (guest/wizpop.golden の 0x081D) @kani(user_moved_flags)
///
/// 篩型で絞らない: 長方形はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Rect, Rect) -> Option<u32>)]
pub(in crate::win::user32) fn moved_flags(now: Rect, target: Rect) -> Option<u32> {
    let moved = (now.left, now.top) != (target.left, target.top);
    let sized = now.size() != target.size();
    match (moved, sized) {
        (false, false) => None,
        (true, true) => Some(0),
        (false, true) => Some(SWP_NOMOVE | seq::SWP_NOCLIENTMOVE),
        (true, false) => Some(SWP_NOSIZE | seq::SWP_NOCLIENTSIZE),
    }
}

/// 隠れたウィンドウを動かす列の、WM_WINDOWPOSCHANGING の後の段。
///
/// # 契約
/// - 拒む: 位置だけが変わり、ずらした座標が 32 ビットに収まらなければ `End`。移す先が無ければ内部の不変条件の違反
/// - 後: ウィンドウが無くなったか、範囲に収めた移す先が今の長方形と同じなら、移す先を忘れて段は無い。位置だけが違えば、ウィンドウとクライアントの長方形をずらし、WM_WINDOWPOSCHANGED と (子でなければ) アイコンを尋ねる段 @test(sake::guests wizpop::the_default_host_matches_windows)。大きさも違えば WM_NCCALCSIZE・WM_WINDOWPOSCHANGED と、(子でなければ) アイコンを尋ねる段 @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests scrollbars::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 変えうる user — 移す先を忘れた後で、子孫の座標が 32 ビットに収まらないと分かって止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> Result<Vec<Step>, End>)]
pub(super) fn moved_steps(user: &mut User, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let target = user.placing.get(&hwnd).copied().ok_or(crate::win::state("動かす先の長方形が無い"))?;
    let now = user.windows.get(&hwnd).map(|window| (window.window, window.client));
    // 子には題名の欄が無く、アイコンを尋ねない (guest/ctltwo.golden の movewindow)。
    let child = user.windows.get(&hwnd).is_some_and(|window| matches!(window.family, super::Family::Child { .. }));
    let icons = (!child).then_some(Step::AskIcons(hwnd));
    let Some((now, client, kept)) = now.and_then(|(now, client)| moved_flags(now, target).map(|kept| (now, client, kept))) else {
        user.placing.remove(&hwnd);
        return Ok(Vec::new());
    };
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd, message, wparam, lparam, check });
    let changed = send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd, after: HWND_TOP, flags: MOVED_HIDDEN | kept }, Check::Nothing);
    if kept & SWP_NOSIZE != 0 {
        user.placing.remove(&hwnd);
        let shift = target.left.checked_sub(now.left).zip(target.top.checked_sub(now.top));
        let client = shift.and_then(|(across, down)| client.moved(across, down));
        client.and_then(|client| user.place(hwnd, target, client)).ok_or(unsupported("SetWindowPos", User32Case::MoveOverflow))?;
        return Ok(std::iter::once(changed).chain(icons).collect());
    }
    let sized = send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd, after: HWND_TOP, flags: MOVE_CALC | kept }, Check::CalcSize(hwnd));
    Ok([sized, changed].into_iter().chain(icons).collect())
}

/// # 契約
/// - 拒む: 無いウィンドウなら `End`
/// - 後: 自分と親から上の全てが見えれば TRUE、他は FALSE @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn is_window_visible(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    ctx.dll().window(hwnd).ok_or(unsupported("IsWindowVisible", User32Case::MissingWindow))?;
    Ok(Reply::Return(u32::from(super::family::shown(ctx.dll(), Hwnd(hwnd)))))
}

/// # 契約
/// - 拒む: 無いウィンドウなら `End`
/// - 後: ウィンドウは最大化できない (WS_MAXIMIZE を持たない) ので FALSE
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn is_zoomed(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    ctx.dll().window(hwnd).ok_or(unsupported("IsZoomed", User32Case::MissingWindow))?;
    Ok(Reply::Return(FALSE))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`iconic_answer`] (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests ownedpop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn is_iconic(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    match super::api::window_or_fail(ctx, hwnd, FALSE)? {
        Ok(window) => Ok(Reply::Return(iconic_answer(window.style))),
        Err(reply) => Ok(reply),
    }
}

/// IsIconic の答え。
///
/// # 契約
/// - 後: 様式に WS_MINIMIZE が立てば TRUE、無ければ FALSE (Windows 実機 guest/ownedpop.golden の iconic.popup・iconic.owner) @test(sake::guests ownedpop::the_default_host_matches_windows) @kani(user_iconic_style)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを見るだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn iconic_answer(style: u32) -> u32 {
    if style & super::accel::WS_MINIMIZE == 0 { FALSE } else { TRUE }
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`super::family::parent_answer`] (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_parent(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    match super::api::window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => Ok(Reply::Return(super::family::parent_answer(window.family, window.style))),
        Err(reply) => Ok(reply),
    }
}

/// 重なるウィンドウへの様式 `value` の書き込みの後の様式。重なるウィンドウは WS_CLIPSIBLINGS を外せない (guest/dxutwin.golden の
/// restyle: 0x00CA0000 を書くと 0x04CA0000 のまま)。
///
/// # 契約
/// - 後: 子なら `value`、他は WS_CLIPSIBLINGS を足した様式 @kani(user_kept_style)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを足すだけ)
#[flux_rs::sig(fn(u32, bool) -> u32)]
pub(super) const fn kept_style(value: u32, child: bool) -> u32 {
    if child { value } else { value | WS_CLIPSIBLINGS }
}

/// SetWindowLongA の GWL_STYLE・GWL_EXSTYLE (`index`): 後の様式が今と同じ様式を書く (Windows 実機: 同じでも WM_STYLECHANGING と
/// WM_STYLECHANGED を送る)。題名の欄のあるウィンドウの拡張の様式は、まだ題名の欄のアイコンを尋ねていなければ、WM_STYLECHANGED の
/// 既定の処理が、同じ値でも尋ねる (guest/ownedform.golden の exstyle)。
///
/// # 契約
/// - 拒む: 後の様式 (GWL_STYLE は [`kept_style`]) が今と違うなら `End`
/// - 後: WM_STYLECHANGING (`index`、前と渡した様式) と WM_STYLECHANGED (前と後の様式) を送る列を始め、前の様式を返す @test(the_sdlwindow_scenario_translated_matches_windows) @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests ownedform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn set_style(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, index: u32, value: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let (style, ex_style) = ctx.dll().window(hwnd.0).map_or((0, 0), |window| (window.style, window.ex_style));
    let (old, kept) = if index == super::caption::GWL_EXSTYLE { (ex_style, value) } else { (style, kept_style(value, style & WS_CHILD != 0)) };
    if old != kept {
        return Err(unsupported("SetWindowLongA", User32Case::ChangeStyle));
    }
    let send = |message, new| Step::Send(Send { hwnd, message, wparam: Param::Value(index), lparam: Param::Style([old, new]), check: Check::Nothing });
    seq::run(ctx, at.thread, vec![send(WM_STYLECHANGING, value), send(WM_STYLECHANGED, kept)], Done::Value(old))
}

/// SetWindowPos の SWP_HIDEWINDOW (旗 0x97) で隠すと測ったウィンドウか: 子の無いトップレベルの、隠れたウィンドウか、
/// 前面でない活性の見えるウィンドウ (体験版 c02c の Delphi の TApplication。Windows 実機 guest/swphide.golden)。
///
/// # 契約
/// - 拒む: トップレベルでないか子のある、または前面でない活性でない見えるウィンドウは [`User32Case::HideUnmeasured`] @kani(user_hide_case)
/// - 後: 見えれば [`Hiding::Shown`]、隠れていれば [`Hiding::Hidden`] @test(sake::guests swphide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 真偽はどの組でも (比べるだけ)
#[flux_rs::spec(fn(bool, bool, bool) -> Result<Hiding, User32Case>)]
pub(in crate::win::user32) const fn hide_case(lone_top: bool, visible: bool, active_behind: bool) -> Result<Hiding, User32Case> {
    match (lone_top, visible, active_behind) {
        (false, _, _) | (true, true, false) => Err(User32Case::HideUnmeasured),
        (true, true, true) => Ok(Hiding::Shown),
        (true, false, _) => Ok(Hiding::Hidden),
    }
}

/// SetWindowPos の SWP_HIDEWINDOW で隠す形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Hiding {
    /// 見える: WM_WINDOWPOSCHANGING・隠す・WM_WINDOWPOSCHANGED。活性とフォーカスは残す。
    Shown,
    /// 隠れている: WM_WINDOWPOSCHANGING だけ。
    Hidden,
}

/// SetWindowPos(`hwnd`, .., SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW) で隠す。
///
/// # 契約
/// - 拒む: [`hide_case`] の拒むウィンドウは `Unsupported`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 見えれば WM_WINDOWPOSCHANGING (旗 0x97)・隠す・WM_WINDOWPOSCHANGED (旗 0x20001897)、隠れていれば WM_WINDOWPOSCHANGING だけを送って TRUE。活性とフォーカスと最後のエラーは変えない (guest/swphide.golden) @test(sake::guests swphide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Reply, End>)]
fn hide(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let at = ctx.at();
    let window = ctx.dll().window(hwnd.0).ok_or(crate::win::state("確かめたウィンドウが無い"))?;
    let lone_top = super::family::parent_word(window.family) == 0 && super::family::first_leaf(ctx.dll(), hwnd).is_none() && super::family::owned(ctx.dll(), hwnd).is_none();
    let desktop = &ctx.dll().desktop;
    let active_behind = desktop.activation.active() == Some(hwnd) && desktop.activation.behind();
    let case = hide_case(lone_top, window.visible, active_behind).map_err(|case| unsupported("SetWindowPos", case))?;
    let steps = match case {
        Hiding::Shown => {
            let [changing, hidden, changed] = super::destroy::hiding_steps(hwnd, window.window, false);
            vec![changing, hidden, changed, Step::Effect(Effect::Arranged)]
        }
        Hiding::Hidden => {
            let [changing, ..] = super::destroy::hiding_steps(hwnd, window.window, false);
            vec![changing]
        }
    };
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}
