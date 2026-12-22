//! ウィンドウを置く関数: SetWindowPos・MoveWindow・IsWindowVisible・IsZoomed・GetParent。SetWindowLongA の様式の書き換えは [`style`]、
//! 見えるウィンドウの MoveWindow は [`visible`]。
//!
//! Windows 実機の順 (guest/sdlwindow.golden、SDL 1.2 が SDL_SetVideoMode でウィンドウを見せる順):
//! 隠れた枠つきのウィンドウへの SetWindowPos(HWND_NOTOPMOST、SWP_NOMOVE | SWP_NOCOPYBITS |
//! SWP_SHOWWINDOW) は、WM_WINDOWPOSCHANGING (既定の処理が WM_GETMINMAXINFO を送る)、WM_NCCALCSIZE (wParam 1)、Z 順の
//! WM_WINDOWPOSCHANGING、活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE (0。前面にはしない)・WM_ACTIVATE・
//! フォーカス)、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED (既定の処理が WM_SIZE を送る) の順に
//! 送る。DWM の WM_DWMNCRENDERINGCHANGED は作ったときに投函してある。
//!
//! 隠れた枠つきの重なるウィンドウへの MoveWindow (e155 の体験版。guest/movewin.golden) と SetWindowPos(SWP_NOZORDER |
//! SWP_NOACTIVATE) (b502 の体験版。guest/flatsb.golden) は、WM_WINDOWPOSCHANGING (SWP_NOZORDER | SWP_NOACTIVATE。既定の処理が
//! WM_GETMINMAXINFO を送る) を送り、長方形が変わらなければそれで終える。変わればその後の列は [`relocation`] の通りで、
//! まだ題名の欄のアイコンを尋ねていないウィンドウなら尋ねる ([`super::caption::ask_icons`])。
//!
//! 大きさ 0 の隠れた題名の欄のあるポップアップを、活性にせずに見せる SetWindowPos ([`SHOW_QUIET`]。Delphi の TApplication を
//! 見せる b502 の体験版。guest/toolpopup.golden) は WM_WINDOWPOSCHANGING と WM_WINDOWPOSCHANGED だけを送り、アイコンを
//! まだなら尋ねる。もう一度呼べば WM_WINDOWPOSCHANGING だけを送る。
//!
//! 隠れたウィンドウの枠を変える SetWindowPos (SWP_FRAMECHANGED。113f の体験版。guest/sysmenuthick.golden) は SetMenu・
//! DrawMenuBar と同じ列 ([`crate::win::user32::menu::set`]) を、渡した旗と他のアプリのウィンドウの後ろの窓で送る ([`frame_request`])。

pub(in crate::win::user32) mod hidden;
mod hide;
pub(in crate::win::user32) mod style;
pub(in crate::win::user32) mod visible;

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use super::input::{OTHER_APP_THREAD, SWP_ZORDER, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::family::WS_CHILD;
use super::input::api::OTHER_APP_WINDOW;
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
pub(super) const HWND_TOP: u32 = 0;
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
pub(super) const SWP_NOMOVE: u32 = 0x0002;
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
pub(super) const WM_NCCALCSIZE: u32 = 0x0083;
pub(super) const WM_NCPAINT: u32 = 0x0085;
const WM_ERASEBKGND: u32 = 0x0014;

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
/// - 拒む: 別のスレッドのウィンドウの [`super::across::set_window_pos`] の拒むもの、(見えない親の同じ親のコントロール同士の重ね順、枠を変える組、[`move_shown`]・[`move_hidden`]・[`super::reshape::reshape`]・[`show_quiet`]・[`move_dialog`]・[`hidden::replace`]・[`make_topmost`]・[`place_hidden`] の組の他の) HWND_NOTOPMOST 以外の Z 順、SWP_NOMOVE・SWP_NOCOPYBITS・SWP_SHOWWINDOW 以外の組、見えるか枠の無いウィンドウ、他のアプリが前面か活性のウィンドウがあるときなら `End`
/// - 後: 見えない親のコントロールを同じ親のコントロールの次に置く SWP_NOSIZE | SWP_NOMOVE | SWP_NOOWNERZORDER は何も送らずに重ね順だけを替えて TRUE (guest/richedit.golden の order)。SWP_NOZORDER は [`move_shown`]、[`MOVE_FLAGS`] は見えれば [`super::reshape::reshape`] (SWP_NOMOVE を足したものも)、隠れていれば [`move_hidden`]、[`SHOW_QUIET`] は [`show_quiet`]、見える持ち主つきのフォームの HWND_TOP は [`super::form::raise`]。他は移す先の長方形 (今の左上と `cx`・`cy`) を覚え、大きさを変えて見せ、前面にせずに活性にする Windows と同じ順の列を始めて TRUE @test(the_sdlwindow_scenario_translated_matches_windows)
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
        return super::child::shift::set_pos(ctx, Hwnd(hwnd), parent, [after, x, y, cx, cy, flags]);
    }
    if let Some(request) = frame_request(after, flags) {
        return super::menu::set::reframe(ctx, API, hwnd, request);
    }
    let given = [x, y, cx, cy].map(u32::cast_signed);
    if (flags == SWP_NOZORDER | SWP_NOSIZE || after == HWND_TOP && flags == SWP_NOSIZE) && matches!(ctx.dll().window(hwnd).map(|window| &window.role), Some(super::Role::Dialog(_))) {
        return move_dialog(ctx, Hwnd(hwnd), given, flags);
    }
    // 題名の欄とメニューの行のあるポップアップ (体験版 4025) と、重なるウィンドウ (DXUT) は、送る列が違う。
    if (after, flags) == (HWND_NOTOPMOST, 0) && ctx.dll().window(hwnd).is_some_and(|window| window.style & super::frame::WS_POPUP != 0) {
        return hidden::replace(ctx, Hwnd(hwnd), given);
    }
    match flags {
        SWP_NOZORDER => return move_shown(ctx, Hwnd(hwnd), given),
        MOVE_FLAGS | super::reshape::SIZE_FLAGS if ctx.dll().window(hwnd).is_some_and(|window| window.visible) => return super::reshape::reshape(ctx, hwnd, given, flags),
        MOVE_FLAGS => return move_hidden(ctx, API, hwnd, given, true),
        SHOW_QUIET => return show_quiet(ctx, Hwnd(hwnd), given),
        _ => {}
    }
    if after == HWND_TOPMOST && flags == SWP_ORDER_ONLY {
        return make_topmost(ctx, Hwnd(hwnd));
    }
    if flags == super::destroy::SWP_HIDE {
        return hide::hide(ctx, Hwnd(hwnd));
    }
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if let super::Family::Owned { owner } = window.family
        && window.visible
        && (after, flags) == (HWND_TOP, super::form::FRONT)
    {
        return super::form::raise(ctx, Hwnd(hwnd), owner, given);
    }
    if after != HWND_NOTOPMOST {
        return Err(unsupported(API, User32Case::OtherZOrder));
    }
    if let Some(shape) = hidden_shape(flags) {
        return place_hidden(ctx, Hwnd(hwnd), given, shape);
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
        changing(handle, given, flags),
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
pub(super) const fn positioning(hwnd: Hwnd, after: u32, rect: [i32; 4], flags: u32) -> Step {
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

/// 後ろの窓が NULL の WM_WINDOWPOSCHANGED (送るときの位置と大きさ、旗 `flags`) を送る段。
///
/// # 契約
/// - 後: 上の段 @test(sake::guests swpmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, u32) -> Step)]
pub(super) const fn placed(hwnd: Hwnd, flags: u32) -> Step {
    Step::Send(Send { hwnd, message: WM_WINDOWPOSCHANGED, wparam: Param::Value(0), lparam: Param::Placed { hwnd, after: HWND_TOP, flags }, check: Check::Nothing })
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
        placed(handle, SWP_NOZORDER),
        Step::Succeed,
    ];
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// MoveWindow の WM_WINDOWPOSCHANGING の旗 (SWP_NOZORDER | SWP_NOACTIVATE。Windows 実機 guest/movewin.golden)。
pub(super) const MOVE_FLAGS: u32 = SWP_NOZORDER | SWP_NOACTIVATE;
/// SWP_NOSIZE・SWP_NOACTIVATE。
const SWP_NOACTIVATE: u32 = 0x0010;
/// 隠れたウィンドウを動かした WM_WINDOWPOSCHANGED の旗 (MOVE_FLAGS に SWP_NOREDRAW)。
const MOVED_HIDDEN: u32 = MOVE_FLAGS | SWP_NOREDRAW;
/// 活性にせずに見せる SetWindowPos の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW)。
const SHOW_QUIET: u32 = SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW;
/// [`SHOW_QUIET`] で見せた WM_WINDOWPOSCHANGED の旗 (SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE と、見えるようになった印。Windows 実機)。
const SHOWN_QUIET: u32 = SHOW_QUIET | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE | 0x1000_0000;

/// ウィンドウの長方形の変わり方と、送る WINDOWPOS の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Relocation {
    /// 変わらない: 他には何も送らない。
    Same,
    /// 位置だけが変わる: WM_NCCALCSIZE を送らずに WM_WINDOWPOSCHANGED (旗 `placed`)。
    Moved {
        /// WM_WINDOWPOSCHANGED の旗。
        placed: u32,
    },
    /// 大きさが変わる: WM_NCCALCSIZE (旗 `calc`) と WM_WINDOWPOSCHANGED (旗 `placed`)。
    Sized {
        /// WM_NCCALCSIZE の WINDOWPOS の旗。
        calc: u32,
        /// WM_WINDOWPOSCHANGED の旗。
        placed: u32,
    },
}

/// ウィンドウの長方形が、位置 (`moved`) と大きさ (`sized`) のどちらを変えるかから、変わり方と旗。`base` は隠れたウィンドウなら
/// [`MOVED_HIDDEN`]、見えるウィンドウなら [`MOVE_FLAGS`]。
///
/// # 契約
/// - 拒む: なし
/// - 後: どちらも変わらなければ `Same`。WM_WINDOWPOSCHANGED の旗は `base` に、大きさが変わらなければ SWP_NOSIZE と SWP_NOCLIENTSIZE、位置が変わらなければ SWP_NOMOVE と SWP_NOCLIENTMOVE を足したもの。WM_NCCALCSIZE の旗はその旗に SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE を足したもの (Windows 実機 guest/flatsb.golden の place・guest/formmove.golden) @test(sake::guests flatsb::the_default_host_matches_windows) @test(sake::guests formmove::the_default_host_matches_windows) @kani(user_relocation)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを足すだけ)
#[flux_rs::spec(fn(u32, bool, bool) -> Relocation)]
pub(in crate::win::user32) const fn relocation(base: u32, moved: bool, sized: bool) -> Relocation {
    match (moved, sized) {
        (false, false) => Relocation::Same,
        (true, false) => Relocation::Moved { placed: base | SWP_NOSIZE | seq::SWP_NOCLIENTSIZE },
        (false, true) => {
            let placed = base | SWP_NOMOVE | seq::SWP_NOCLIENTMOVE;
            Relocation::Sized { calc: placed | seq::SWP_NOCLIENTSIZE, placed }
        }
        (true, true) => Relocation::Sized { calc: base | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE, placed: base },
    }
}

/// 活性にせずに見せる SetWindowPos ([`SHOW_QUIET`]) で測ったウィンドウか: 題名の欄がありメニューの無い (`menu` が偽)、
/// 大きさ 0 の (`empty`) ポップアップで、他に見えるウィンドウが無い (`alone`)。
///
/// # 契約
/// - 拒む: 題名の欄の無いかポップアップでないかメニューのあるウィンドウ、大きさのあるウィンドウ、他に見えるウィンドウがあるときは、その場合 @kani(user_quiet_show_case)
/// - 後: 測った形なら `Ok(())`
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32, bool, bool, bool) -> Result<(), User32Case>)]
pub(in crate::win::user32) const fn quiet_show_case(style: u32, menu: bool, empty: bool, alone: bool) -> Result<(), User32Case> {
    if !super::frame::is_captioned_popup(style & !super::frame::WS_VISIBLE) || menu {
        return Err(User32Case::QuietShowOtherStyle);
    }
    if !empty {
        return Err(User32Case::QuietShowWithArea);
    }
    if !alone {
        return Err(User32Case::QuietShowAmongVisible);
    }
    Ok(())
}

/// SetWindowPos([`SHOW_QUIET`]) でウィンドウを活性にせずに見せる。
///
/// # 契約
/// - 拒む: 無いウィンドウ、[`quiet_show_case`] の拒む形なら `End`
/// - 後: WM_WINDOWPOSCHANGING (渡した位置と大きさ `given`) を送り、見えていればそれで終えて最後のエラーを変えない。隠れていれば見せて WM_WINDOWPOSCHANGED を送り、まだならアイコンを尋ねる。どちらも TRUE @test(sake::guests toolpopup::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4]) -> Result<Reply, End>)]
fn show_quiet(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, given: [i32; 4]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let alone = ctx.dll().windows.iter().all(|(other, state)| *other == handle || !state.visible);
    quiet_show_case(window.style, window.menu.is_some(), window.window.size() == (0, 0), alone).map_err(|case| unsupported(API, case))?;
    let visible = window.visible;
    let mut steps = vec![positioning(handle, HWND_TOP, given, SHOW_QUIET)];
    if !visible {
        steps.push(Step::Effect(Effect::Show(handle)));
        steps.push(placed(handle, SHOWN_QUIET));
        steps.push(Step::AskIcons(handle));
    }
    let thread = ctx.at().thread;
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 隠れたウィンドウを MoveWindow で動かせると測ったか: 隠れた、題名の欄があり親の無い (重なる) ウィンドウを、描き直しを求めて
/// (`repaint` が真) 動かす形。
///
/// # 契約
/// - 拒む: 題名の欄が無い、ポップアップか子、描き直しを求めないなら、その場合 @kani(user_move_window_case)
/// - 後: 測った形なら `Ok(())`
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32, bool) -> Result<(), User32Case>)]
pub(in crate::win::user32) const fn move_window_case(style: u32, repaint: bool) -> Result<(), User32Case> {
    if style & super::frame::WS_CAPTION != super::frame::WS_CAPTION || style & (super::frame::WS_POPUP | WS_CHILD) != 0 {
        return Err(User32Case::MoveOtherStyle);
    }
    if !repaint {
        return Err(User32Case::MoveWithoutRepaint);
    }
    Ok(())
}

/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでない、見えるウィンドウの [`visible::move_visible`] の拒む形、隠れたウィンドウの [`move_hidden`] の拒む形なら `End`
/// - 後: 見えるウィンドウは [`visible::move_visible`]、隠れたウィンドウは [`move_hidden`] の列を始めて TRUE (Windows 実機 guest/movewin.golden) @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn move_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, x, y, cx, cy, repaint): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "MoveWindow";
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if window.thread != ctx.at().thread {
        return Err(unsupported(API, User32Case::OtherThreadsWindow));
    }
    let rect = [x, y, cx, cy].map(u32::cast_signed);
    if window.visible {
        return visible::move_visible(ctx, hwnd, rect, repaint != 0);
    }
    move_hidden(ctx, API, hwnd, rect, repaint != 0)
}

/// 隠れたウィンドウを `rect` (左、上、幅、高さ) に置く (MoveWindow と、いつも描き直しを求める SetWindowPos([`MOVE_FLAGS`]) の `api`)。
///
/// # 契約
/// - 拒む: 無いウィンドウ、[`move_window_case`] の拒む形、WM_GETMINMAXINFO の既定の範囲が大きさを変える形なら `End`
/// - 後: 移す先の長方形を覚えて WM_WINDOWPOSCHANGING を送り、[`relocation`] の列と、変わったときはまだならアイコンを尋ねる段を始めて TRUE。最後のエラーはアイコンを尋ねる段の他は変えない (Windows 実機 guest/movewin.golden・flatsb.golden) @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, [i32; 4], bool) -> Result<Reply, End>)]
fn move_hidden(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: u32, rect: [i32; 4], repaint: bool) -> Result<Reply, End> {
    let at = ctx.at();
    let window = ctx.dll().window(hwnd).ok_or(unsupported(api, User32Case::MissingWindow))?;
    move_window_case(window.style, repaint).map_err(|case| unsupported(api, case))?;
    let [left, top, width, height] = rect;
    let target = Rect { left, top, right: left.wrapping_add(width), bottom: top.wrapping_add(height) };
    let limits = super::frame::min_max(ctx.dll().desktop.screen, super::frame::window_insets(api, window)?);
    if super::frame::track(target, &limits) != Some(target) {
        return Err(unsupported(api, User32Case::MoveTracked));
    }
    let now = window.window;
    let handle = Hwnd(hwnd);
    ctx.dll_mut().placing.insert(handle, target);
    let mut steps = shift_steps(handle, rect, MOVE_FLAGS, now, target);
    if now != target {
        steps.push(Step::AskIcons(handle));
    }
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// 隠れたウィンドウ `hwnd` を今の長方形 `now` から覚えた移す先 `target` へ動かす段。`given` は渡した位置と大きさ、`flags` は渡した旗。
///
/// # 契約
/// - 後: WM_WINDOWPOSCHANGING と、[`relocation`] の決める列 (変わらなければ移す先を忘れる、位置だけなら運ぶ、大きさが変われば WM_NCCALCSIZE) と WM_WINDOWPOSCHANGED @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形と旗はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, [i32; 4], u32, Rect, Rect) -> Vec<Step>)]
pub(super) fn shift_steps(hwnd: Hwnd, given: [i32; 4], flags: u32, now: Rect, target: Rect) -> Vec<Step> {
    let mut steps = vec![positioning(hwnd, HWND_TOP, given, flags)];
    match relocation(MOVED_HIDDEN, (now.left, now.top) != (target.left, target.top), now.size() != target.size()) {
        Relocation::Same => steps.push(Step::Effect(Effect::Unplace(hwnd))),
        Relocation::Moved { placed: flags } => steps.extend([Step::Effect(Effect::Move(hwnd)), placed(hwnd, flags)]),
        Relocation::Sized { calc, placed: flags } => {
            steps.push(Step::Send(Send { hwnd, message: WM_NCCALCSIZE, wparam: Param::Value(1), lparam: Param::CalcSize { hwnd, after: HWND_TOP, flags: calc }, check: Check::CalcSize(hwnd) }));
            steps.push(placed(hwnd, flags));
        }
    }
    steps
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
