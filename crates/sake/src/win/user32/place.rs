//! ウィンドウを置く関数: SetWindowPos・MoveWindow・IsWindowVisible・IsZoomed・GetParent と、SetWindowLongA の様式の書き換え。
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

#[cfg(kani)]
mod proofs;
pub(in crate::win::user32) mod hidden;

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use super::input::{OTHER_APP_THREAD, SWP_ZORDER, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::input::api::OTHER_APP_WINDOW;
use super::menu::set::{Reframe, SWP_FRAME};
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::{Hwnd, Rect};
use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::Reply;

/// ウィンドウを置く関数。
pub static APIS: [Api; 6] = [
    api!(User32, "SetWindowPos", set_window_pos),
    api!(User32, "MoveWindow", move_window),
    api!(User32, "IsWindowVisible", is_window_visible),
    api!(User32, "IsZoomed", is_zoomed),
    api!(User32, "IsIconic", is_iconic),
    api!(User32, "GetParent", get_parent),
];

/// HWND_NOTOPMOST。
pub(super) const HWND_NOTOPMOST: u32 = (-2i32).cast_unsigned();
/// HWND_TOP。
const HWND_TOP: u32 = 0;
/// HWND_BOTTOM。
const HWND_BOTTOM: u32 = 1;
/// HWND_TOPMOST。
const HWND_TOPMOST: u32 = (-1i32).cast_unsigned();
/// 枠を変える SetWindowPos の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_FRAMECHANGED)。
const REFRAME: u32 = 0x0033;
/// 持ち主の Z 順を変えない枠を変える SetWindowPos の旗 (REFRAME | SWP_NOOWNERZORDER)。
const REFRAME_KEEP_OWNER: u32 = REFRAME | 0x0200;
/// SWP_NOZORDER・SWP_NOREDRAW。
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOREDRAW: u32 = 0x0008;
/// 枠を変える SetWindowPos の WM_NCCALCSIZE の WINDOWPOS の旗: WM_WINDOWPOSCHANGED の旗に SWP_NOCLIENTSIZE と
/// SWP_NOCLIENTMOVE を足したもの (Windows 実機 guest/sysmenuthick.golden の pos_flags)。
const CALC_NOTOPMOST: u32 = REFRAME_KEEP_OWNER | SWP_NOZORDER | SWP_NOREDRAW | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;
const CALC_TOP: u32 = REFRAME | SWP_NOREDRAW | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;
/// SWP_NOSIZE・SWP_NOMOVE・SWP_SHOWWINDOW・SWP_NOCOPYBITS。
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_SHOWWINDOW: u32 = 0x0040;
const SWP_NOCOPYBITS: u32 = 0x0100;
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
        && let (Some(control), Some(sibling)) = (super::control::own_control(ctx, Hwnd(hwnd))?, super::control::own_control(ctx, Hwnd(after))?)
        && let Some(parent) = super::control::order::reorderable(ctx.dll(), control, sibling)
    {
        super::control::order::reorder(ctx, parent, control, sibling)?;
        return Ok(Reply::Return(TRUE));
    }
    if let super::Family::Child { parent, .. } = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?.family {
        return super::child::reorder(ctx, Hwnd(hwnd), parent, [after, x, y, cx, cy, flags]);
    }
    if let Some(request) = frame_request(after, flags) {
        return super::menu::set::reframe(ctx, API, hwnd, request);
    }
    if (after, flags) == (HWND_NOTOPMOST, 0) {
        return hidden::replace(ctx, Hwnd(hwnd), [x, y, cx, cy].map(u32::cast_signed));
    }
    if flags == SWP_NOZORDER {
        return move_shown(ctx, hwnd, [x, y, cx, cy].map(u32::cast_signed));
    }
    if flags == super::destroy::SWP_HIDE {
        return hide(ctx, Hwnd(hwnd));
    }
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if after != HWND_NOTOPMOST {
        return Err(unsupported(API, User32Case::OtherZOrder));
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
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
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

/// 後ろの窓を他のアプリのウィンドウにした WM_WINDOWPOSCHANGING (`rect` は左、上、幅、高さ) の段。
///
/// # 契約
/// - 拒む: なし
/// - 後: `handle` への段 @test(sake::guests swpmenu::the_default_host_matches_windows) @test(sake::guests sdlwindow::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形と旗はどの値でも (段に写すだけ)
#[flux_rs::spec(fn(Hwnd, [i32; 4], u32) -> Step)]
const fn changing(handle: Hwnd, rect: [i32; 4], flags: u32) -> Step {
    let pos = Param::Pos(WindowPos { hwnd: handle, after: OTHER_APP_WINDOW, rect, flags });
    Step::Send(Send { hwnd: handle, message: WM_WINDOWPOSCHANGING, wparam: Param::Value(0), lparam: pos, check: Check::Nothing })
}

/// `handle` を、他のアプリを前面に残したまま活性にする段: Z 順の WM_WINDOWPOSCHANGING と、WM_ACTIVATEAPP・WM_NCACTIVATE (0)・
/// WM_ACTIVATE・フォーカス。
///
/// # 契約
/// - 拒む: なし
/// - 後: 上の順の段 @test(sake::guests swpmenu::the_default_host_matches_windows) @test(sake::guests sdlwindow::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (段に写すだけ)
#[flux_rs::spec(fn(Hwnd) -> [Step; 7])]
fn activation_behind(handle: Hwnd) -> [Step; 7] {
    let send = |message, wparam, lparam| Step::Send(Send { hwnd: handle, message, wparam, lparam, check: Check::Nothing });
    [
        changing(handle, [0; 4], SWP_ZORDER),
        Step::Effect(Effect::ActivateBehind(handle)),
        send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(OTHER_APP_THREAD)),
        send(WM_NCACTIVATE, Param::Value(0), Param::Value(0)),
        send(WM_ACTIVATE, Param::Value(1), Param::Value(0)),
        Step::FocusIfNone(handle),
        Step::FocusSettled(handle),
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
#[flux_rs::spec(fn(&mut Ctx<User>, u32, [i32; 4]) -> Result<Reply, End>)]
fn move_shown(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, rect: [i32; 4]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let at = ctx.at();
    let handle = Hwnd(hwnd);
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let (width, height) = window.client.size();
    let presence = match (window.visible, ctx.dll().desktop.activation.active() == Some(handle)) {
        (false, _) => Presence::Hidden,
        (true, false) => Presence::Inactive,
        (true, true) => Presence::Active,
    };
    let [left, top, cx, cy] = rect;
    let target = Rect { left, top, right: left.wrapping_add(cx), bottom: top.wrapping_add(cy) };
    let shape = shown_move_case(presence, window.style, window.menu.is_some(), width == 0 || height == 0, target == window.window).map_err(|case| unsupported(API, case))?;
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let changing = send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after: HWND_TOP, rect, flags: SWP_NOZORDER }), Check::Nothing);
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
/// MoveWindow の WM_WINDOWPOSCHANGING の旗 (SWP_NOZORDER | SWP_NOACTIVATE。Windows 実機 guest/movewin.golden)。
const MOVE_FLAGS: u32 = SWP_NOZORDER | 0x0010;
/// 隠れたウィンドウを動かした WM_WINDOWPOSCHANGED の旗 (MOVE_FLAGS に SWP_NOREDRAW)。
const MOVED_HIDDEN: u32 = MOVE_FLAGS | SWP_NOREDRAW;
/// 隠れたウィンドウを動かす WM_NCCALCSIZE の WINDOWPOS の旗 (MOVED_HIDDEN に SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE)。
const MOVE_CALC: u32 = MOVED_HIDDEN | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;

/// 見えるウィンドウの MoveWindow の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum VisibleMove {
    /// 今の長方形と同じ: WM_WINDOWPOSCHANGING だけを送る。
    Same,
    /// クライアントが動いて広がる。
    Grown,
}

/// MoveWindow の移す先の長方形と今の長方形の関係。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Target {
    /// 今と同じ長方形。
    Same,
    /// クライアントの左上が動き、幅と高さのどちらも縮まずに広がる ([`client_grows`])。
    Grows,
    /// 他 (縮むか、大きさが同じか、左上が動かない)。
    Other,
}

/// 見えるウィンドウの MoveWindow で測った形か: 活性で (`presence`)、題名の欄とメニューのあるポップアップ (`style`・`menu`。子の
/// 無いウィンドウ) を、描き直しを求めて (`repaint`)、今と同じ長方形か広がる長方形 (`target`) へ動かす形
/// (guest/fullwin.golden の widen・again)。
///
/// # 契約
/// - 拒む: 題名の欄が無いかメニューが無いかポップアップでない、描き直しを求めない、活性でない、縮むか動かないなら、その場合 @kani(user_visible_move_case)
/// - 後: 測った形
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32, bool, bool, Presence, Target) -> Result<VisibleMove, User32Case>)]
pub(in crate::win::user32) const fn visible_move_case(style: u32, menu: bool, repaint: bool, presence: Presence, target: Target) -> Result<VisibleMove, User32Case> {
    if style & super::frame::WS_CAPTION != super::frame::WS_CAPTION || style & (super::frame::WS_POPUP | WS_CHILD) != super::frame::WS_POPUP || !menu {
        return Err(User32Case::MoveVisibleOtherWindow);
    }
    if !repaint {
        return Err(User32Case::MoveWithoutRepaint);
    }
    match (presence, target) {
        (Presence::Hidden | Presence::Inactive, _) => Err(User32Case::MoveVisibleInactive),
        (Presence::Active, Target::Same) => Ok(VisibleMove::Same),
        (Presence::Active, Target::Grows) => Ok(VisibleMove::Grown),
        (Presence::Active, Target::Other) => Err(User32Case::MoveVisibleShrinks),
    }
}

/// クライアントの長方形が `old` から `new` へ、左上が動き、幅と高さのどちらも縮まずどちらかが広がるか。
///
/// # 契約
/// - 後: 左上が違い、幅と高さがどちらも前以上で、大きさが違えば真 @kani(user_client_grows)
///
/// 篩型で絞らない: 長方形はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Rect, Rect) -> bool)]
pub(in crate::win::user32) fn client_grows(old: Rect, new: Rect) -> bool {
    let ((width, height), (wide, tall)) = (old.size(), new.size());
    (old.left, old.top) != (new.left, new.top) && wide >= width && tall >= height && (wide, tall) != (width, height)
}

/// 見えるウィンドウを `rect` (左、上、幅、高さ) へ動かす (MoveWindow)。
///
/// Windows 実機 (guest/fullwin.golden の widen・again): WM_WINDOWPOSCHANGING (渡した値、旗 SWP_NOZORDER | SWP_NOACTIVATE) を
/// 送り、長方形が今と同じならそれで終える (最後のエラーは変えない)。違えば WM_NCCALCSIZE (wParam 1)、WM_NCPAINT (wParam は
/// 枠とクライアントの広がった所の、画面に見える領域)、WM_ERASEBKGND (広がった所だけ)、WM_WINDOWPOSCHANGED (既定の処理が
/// WM_MOVE と WM_SIZE を送る)、メニューの行の WM_UAHINITMENU の順に送り、最後のエラーを 0 にし、カーソルの下のウィンドウへ
/// WM_MOUSEMOVE を作る。前のクライアントの画素は新しいクライアントの左上に残る ([`super::grow`])。
///
/// # 契約
/// - 拒む: [`visible_move_case`] の拒む形、大きさが変わると全体を描き直すクラス (CS_HREDRAW・CS_VREDRAW)、子のあるウィンドウなら `End`
/// - 後: 移す先を覚えて上の列を始め、TRUE。同じ長方形なら WM_WINDOWPOSCHANGING の後に移す先を忘れる @test(sake::guests fullwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, [i32; 4], bool) -> Result<Reply, End>)]
fn move_visible(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, rect: [i32; 4], repaint: bool) -> Result<Reply, End> {
    const API: &str = "MoveWindow";
    let at = ctx.at();
    let handle = Hwnd(hwnd);
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let [left, top, cx, cy] = rect;
    let target = Rect { left, top, right: left.wrapping_add(cx), bottom: top.wrapping_add(cy) };
    let mut insets = super::frame::window_insets(API, window)?;
    if window.menu.is_some() {
        // 前の行の高さ (幅が広がれば行は増えない)。
        insets.top = window.client.top.saturating_sub(window.window.top);
    }
    let presence = if ctx.dll().desktop.activation.active() == Some(handle) { Presence::Active } else { Presence::Inactive };
    let change = if target == window.window {
        Target::Same
    } else if client_grows(window.client, insets.client(target)) {
        Target::Grows
    } else {
        Target::Other
    };
    let shape = visible_move_case(window.style, window.menu.is_some(), repaint, presence, change).map_err(|case| unsupported(API, case))?;
    let redrawn = ctx.dll().local.classes.get(&window.atom).is_none_or(|class| class.style & CS_REDRAW != 0);
    if redrawn || !window.children.is_empty() {
        return Err(unsupported(API, User32Case::MoveVisibleOtherWindow));
    }
    let before = window.client.size();
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let changing = send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after: HWND_TOP, rect, flags: MOVE_FLAGS }), Check::Nothing);
    let steps = match shape {
        VisibleMove::Same => vec![changing, Step::Effect(Effect::Unplace(handle))],
        VisibleMove::Grown => vec![
            changing,
            send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: HWND_TOP, flags: MOVE_FLAGS | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE }, Check::CalcSize(handle)),
            Step::Effect(Effect::Grown { hwnd: handle, before }),
            send(WM_NCPAINT, Param::Repaint(handle), Param::Value(0), Check::Nothing),
            send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
            send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: HWND_TOP, flags: MOVE_FLAGS }, Check::Nothing),
            super::menu::init_menu(handle),
            Step::Succeed,
            Step::Effect(Effect::Arranged),
        ],
    };
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// CS_VREDRAW | CS_HREDRAW。
const CS_REDRAW: u32 = 0x0003;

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
/// - 拒む: 呼んだスレッドのウィンドウでない、隠れたウィンドウの [`move_window_case`] の拒む形、見えるウィンドウの [`move_visible`] の拒む形、WM_GETMINMAXINFO の既定の範囲が大きさを変える形なら `End`
/// - 後: 見えるウィンドウは [`move_visible`]。隠れたウィンドウは移す先の長方形を覚えて WM_WINDOWPOSCHANGING を送り、長方形が今と同じならそれで終え、違えば WM_NCCALCSIZE・WM_WINDOWPOSCHANGED と、まだならアイコンを尋ねる段を送る列を始めて TRUE。最後のエラーはアイコンを尋ねる段の他は変えない (Windows 実機 guest/movewin.golden) @test(sake::guests movewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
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
    let rect = [x, y, cx, cy].map(u32::cast_signed);
    if window.visible {
        return move_visible(ctx, hwnd, rect, repaint != 0);
    }
    move_window_case(window.style, repaint != 0).map_err(|case| unsupported(API, case))?;
    let [left, top, width, height] = rect;
    let target = Rect { left, top, right: left.wrapping_add(width), bottom: top.wrapping_add(height) };
    let limits = super::frame::min_max(ctx.dll().desktop.screen, super::frame::window_insets(API, window)?);
    if super::frame::track(target, &limits) != Some(target) {
        return Err(unsupported(API, User32Case::MoveTracked));
    }
    let unchanged = target == window.window;
    let asked = window.caption_icons_asked;
    let handle = Hwnd(hwnd);
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let mut steps = vec![send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after: HWND_TOP, rect: [left, top, width, height], flags: MOVE_FLAGS }), Check::Nothing)];
    if unchanged {
        steps.push(Step::Effect(Effect::Unplace(handle)));
        return seq::run(ctx, at.thread, steps, Done::Value(TRUE));
    }
    steps.push(send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: HWND_TOP, flags: MOVE_CALC }, Check::CalcSize(handle)));
    steps.push(send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: HWND_TOP, flags: MOVED_HIDDEN }, Check::Nothing));
    if !asked {
        steps.extend(super::caption::ask_icons(ctx.dll_mut(), handle));
    }
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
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

/// ウィンドウ `hwnd` を、覚えた移す先の長方形 ([`User::placing`]) へ、大きさを変えずに動かす (guest/swpmenu.golden)。
///
/// # 契約
/// - 拒む: 移す先かウィンドウが無ければ内部の不変条件の違反
/// - 後: ウィンドウの長方形は移す先、クライアントは左上の差だけ動く。移す先は忘れる @test(sake::guests swpmenu::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 変えうる user — 移す先を忘れた後でウィンドウが無いと分かる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> Result<(), End>)]
pub(super) fn shift(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    let target = user.placing.remove(&hwnd).ok_or(crate::win::state("移す先の長方形が無い"))?;
    let window = user.windows.get_mut(&hwnd).ok_or(crate::win::state("移すウィンドウが無い"))?;
    let (dx, dy) = (target.left.wrapping_sub(window.window.left), target.top.wrapping_sub(window.window.top));
    window.window = target;
    let client = window.client;
    let [left, top, right, bottom] = super::rects::offset([client.left, client.top, client.right, client.bottom], dx, dy);
    window.client = Rect { left, top, right, bottom };
    Ok(())
}

/// SetWindowLongA の GWL_STYLE で書けると測った様式か: 今と同じ様式か、見える (`visible`)、題名の欄とメニュー (`menu`) の
/// あるウィンドウの WS_POPUP だけを替えた様式 (guest/sdlwindow.golden の setstyle、guest/fullwin.golden の style・plain)。
///
/// # 契約
/// - 拒む: 他の変化は `ChangeStyle` @kani(user_style_rewrite)
/// - 後: 測った形なら `Ok(())`
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, bool, bool) -> Result<(), User32Case>)]
pub(in crate::win::user32) const fn style_rewrite_case(old: u32, new: u32, visible: bool, menu: bool) -> Result<(), User32Case> {
    let captioned = old & super::frame::WS_CAPTION == super::frame::WS_CAPTION && old & WS_CHILD == 0;
    if old == new || (old ^ new == super::frame::WS_POPUP && visible && captioned && menu) {
        Ok(())
    } else {
        Err(User32Case::ChangeStyle)
    }
}

/// SetWindowLongA の GWL_STYLE: WM_STYLECHANGING を送り、様式を替え、WM_STYLECHANGED を送る (同じ様式でも送る。Windows 実機)。
///
/// # 契約
/// - 拒む: [`style_rewrite_case`] の拒む様式なら `End`
/// - 後: 上の列 (GWL_STYLE、前と後の様式) を始め、前の様式を返す。最後のエラーは変えない @test(the_sdlwindow_scenario_translated_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn set_style(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, value: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let (old, visible, menu) = ctx.dll().window(hwnd.0).map_or((0, false, false), |window| (window.style, window.visible, window.menu.is_some()));
    style_rewrite_case(old, value, visible, menu).map_err(|case| unsupported("SetWindowLongA", case))?;
    let send = |message| Step::Send(Send { hwnd, message, wparam: Param::Value(GWL_STYLE), lparam: Param::Style([old, value]), check: Check::Nothing });
    seq::run(ctx, at.thread, vec![send(WM_STYLECHANGING), Step::Effect(Effect::Style { hwnd, value }), send(WM_STYLECHANGED)], Done::Value(old))
}

/// GWL_STYLE。
const GWL_STYLE: u32 = (-16i32).cast_unsigned();
/// WS_EX_TOPMOST。
const WS_EX_TOPMOST: u32 = 0x0000_0008;

/// SetWindowLongA の GWL_EXSTYLE に渡した拡張様式 `value` で変わった後の拡張様式。WS_EX_TOPMOST は SetWindowPos でしか
/// 変わらないので、今の拡張様式 `old` に足しても変わらない (Windows 実機 guest/fullwin.golden の exstyle)。
///
/// # 契約
/// - 拒む: 今と同じ拡張様式 (guest/ownedform.golden の exstyle) か、最前面でないウィンドウの今の拡張様式に WS_EX_TOPMOST を足す形の他 (測っていない) は `RewriteExtendedStyle` @kani(user_ex_style_rewrite)
/// - 後: 今の拡張様式
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Result<u32, User32Case>)]
pub(in crate::win::user32) const fn ex_style_rewrite(old: u32, value: u32) -> Result<u32, User32Case> {
    if value == old || (old & WS_EX_TOPMOST == 0 && value == old | WS_EX_TOPMOST) { Ok(old) } else { Err(User32Case::RewriteExtendedStyle) }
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

/// SetWindowLongA の GWL_EXSTYLE: WM_STYLECHANGING (後の様式は渡した値) と WM_STYLECHANGED (後の様式は変わった後の値) を送る。
///
/// # 契約
/// - 拒む: [`ex_style_rewrite`] の拒む形なら `End`
/// - 後: 上の列 (GWL_EXSTYLE、前と後の拡張様式) を始め、前の拡張様式を返す。最後のエラーは変えない @test(sake::guests ownedform::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn set_ex_style(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, value: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let old = ctx.dll().window(hwnd.0).map_or(0, |window| window.ex_style);
    let new = ex_style_rewrite(old, value).map_err(|case| unsupported("SetWindowLongA", case))?;
    let send = |message, after| Step::Send(Send { hwnd, message, wparam: Param::Value(super::caption::GWL_EXSTYLE), lparam: Param::Style([old, after]), check: Check::Nothing });
    seq::run(ctx, at.thread, vec![send(WM_STYLECHANGING, value), Step::Effect(Effect::ExStyle { hwnd, value: new }), send(WM_STYLECHANGED, new)], Done::Value(old))
}
