//! ウィンドウを置く関数: SetWindowPos・MoveWindow ([`super::moving`])・IsWindowVisible・IsZoomed・IsIconic・GetParent。SetWindowLongA の様式の書き換えは
//! [`style`]、見える重なるウィンドウの MoveWindow は [`visible`]。
//!
//! Windows 実機の順 (guest/sdlwindow.golden、SDL 1.2 が SDL_SetVideoMode でウィンドウを見せる順):
//! 隠れた枠つきのウィンドウへの SetWindowPos(HWND_NOTOPMOST、SWP_NOMOVE | SWP_NOCOPYBITS |
//! SWP_SHOWWINDOW) は、WM_WINDOWPOSCHANGING (既定の処理が WM_GETMINMAXINFO を送る)、WM_NCCALCSIZE (wParam 1)、Z 順の
//! WM_WINDOWPOSCHANGING、活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE (0。前面にはしない)・WM_ACTIVATE・
//! フォーカス)、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED (既定の処理が WM_SIZE を送る) の順に
//! 送る。DWM の WM_DWMNCRENDERINGCHANGED は作ったときに投函してある。
//!
//! 隠れた枠つきの重なるウィンドウへの MoveWindow (e155 の体験版。[`super::moving`]) と SetWindowPos(SWP_NOZORDER |
//! SWP_NOACTIVATE) (b502 の体験版。guest/flatsb.golden) は、WM_WINDOWPOSCHANGING (SWP_NOZORDER | SWP_NOACTIVATE。既定の処理が
//! WM_GETMINMAXINFO を送る) を送り、長方形が変わらなければそれで終える。変わればその後の列は [`relocation`] の通りで、
//! まだ題名の欄のアイコンを尋ねていないウィンドウなら尋ねる ([`super::caption::ask_icons`])。
//!
//! 大きさ 0 の隠れた題名の欄のあるポップアップを、活性にせずに見せる SetWindowPos ([`SHOW_QUIET`]。Delphi の TApplication を
//! 見せる b502 の体験版。guest/toolpopup.golden) は WM_WINDOWPOSCHANGING と WM_WINDOWPOSCHANGED だけを送り、アイコンを
//! まだなら尋ねる。もう一度呼べば WM_WINDOWPOSCHANGING だけを送る。
//! 隠れた枠つきの重なるウィンドウへの SetWindowPos(SWP_NOZORDER | SWP_FRAMECHANGED) (体験版 9e38。guest/widewin.golden) は、
//! 見えないまま活性にもする ([`place_hidden`])。
//!
//! 画面の外で準備してから見せるポップアップ (体験版 47d8) は [`offscreen`]。
//!
//! 隠れたウィンドウの枠を変える SetWindowPos (SWP_FRAMECHANGED。113f の体験版。guest/sysmenuthick.golden) は SetMenu・
//! DrawMenuBar と同じ列 ([`crate::menu::set`]) を、渡した旗と他のアプリのウィンドウの後ろの窓で送る ([`frame_request`])。

pub(crate) mod asked;
pub(super) mod fit;
mod reorder;
mod framed;
pub(crate) mod hidden;
mod hide;
pub(crate) mod reframe;
pub(crate) mod style;
pub(crate) mod visible;

pub use self::fit::fit_client;

use crate::input::front::Call;
use sake_user32_core::fronting::To;
use sake::win::args::{Coord, Extent, Flags};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use super::family::WS_CHILD;
use super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::input::api::OTHER_APP_WINDOW;
use super::menu::set::{Reframe, SWP_FRAME};
use super::moving::move_window;
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::stacking::{Lift, Standing};
use super::{Hwnd, Rect};
use self::framed::{PLACE_FRAMED, place_framed};
use sake::end::End;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::error::WinError;
use sake::win::Reply;
pub(super) use self::asked::{asking, requested};

mod offscreen;
pub(crate) use offscreen::shifted;
pub(crate) mod reveal;
#[cfg(kani)]
mod proofs;

/// ウィンドウを置く関数。
pub static APIS: [Api; 7] = [
    row!(User32, "SetWindowPos", portable set_window_pos),
    row!(User32, "BringWindowToTop", portable bring_window_to_top),
    row!(User32, "MoveWindow", portable move_window),
    row!(User32, "IsWindowVisible", portable is_window_visible),
    row!(User32, "IsZoomed", portable is_zoomed),
    row!(User32, "IsIconic", portable is_iconic),
    row!(User32, "GetParent", portable get_parent),
];

/// WS_EX_TOPMOST。
pub(crate) const WS_EX_TOPMOST: u32 = 0x0000_0008;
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
pub(super) const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOZORDER: u32 = 0x0004;
pub(super) const SWP_NOREDRAW: u32 = 0x0008;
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
pub(super) const WM_ERASEBKGND: u32 = 0x0014;

/// SetWindowPos の後ろの窓 `after` と旗 `flags` が、Windows 実機で測った枠を変える形 (113f の体験版がシステムメニューに
/// 項目を足した後に呼ぶもの。guest/sysmenuthick.golden) なら、重なりの立場 `standing` の隠れたウィンドウの列の形。
///
/// # 契約
/// - 拒む: 下の四つの形の他は `None` (測っていない旗か後ろの窓。SetWindowPos の他の形の扱いに回る)
/// - 後: HWND_NOTOPMOST か HWND_TOP と SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_NOOWNERZORDER (0x233) は、
///   後ろの窓を他のアプリのウィンドウにし、WM_WINDOWPOSCHANGED に SWP_NOREDRAW と、HWND_NOTOPMOST かもう先頭なら SWP_NOZORDER を足す
///   (最後のエラーは変えない)。HWND_TOP と SWP_NOOWNERZORDER の無い 0x33 は、後ろの窓を他のアプリのウィンドウにし、
///   WM_WINDOWPOSCHANGED に SWP_NOREDRAW を足す。組のあるウィンドウなら初めに最後のエラーを 0 にし、組が無くてもう先頭なら SWP_NOZORDER を
///   足す。どちらも WM_NCCALCSIZE の WINDOWPOS の旗は WM_WINDOWPOSCHANGED の旗に SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE を足したもの。SWP_NOZORDER つきの 0x37 は、HWND_TOP・HWND_BOTTOM・HWND_TOPMOST・HWND_NOTOPMOST のどれでも、後ろの窓を渡した値のままにした SetMenu と同じ形 (最後のエラーも最前面の様式も変えない。guest/oncecapframe.golden) @test(sake::guests sysmenuthick::the_default_host_matches_windows) @test(sake::guests ownedpop::the_default_host_matches_windows) @test(sake::guests swpnoz::the_default_host_matches_windows) @test(sake::guests reframeshown::the_default_host_matches_windows) @kani(user_frame_request)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
pub(crate) const fn frame_request(after: u32, flags: u32, standing: Standing) -> Option<Reframe> {
    let (kept, cleared) = match (after, flags) {
        (HWND_NOTOPMOST, REFRAME_KEEP_OWNER) => (true, false),
        (HWND_TOP, REFRAME_KEEP_OWNER) => (standing.front, false),
        (HWND_TOP, REFRAME) => (standing.front && !standing.grouped, standing.grouped),
        (HWND_TOP | HWND_BOTTOM | HWND_TOPMOST | HWND_NOTOPMOST, SWP_FRAME) => return Some(Reframe::unordered(after)),
        _ => return None,
    };
    let placed = flags | SWP_NOREDRAW | if kept { SWP_NOZORDER } else { 0 };
    Some(Reframe { requested: flags, after: OTHER_APP_WINDOW, calc: placed | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE, placed, cleared })
}

/// 位置と大きさを替えない SetWindowPos (`flags` が SWP_NOSIZE | SWP_NOMOVE と、あれば SWP_NOACTIVATE) の、後ろの窓
/// `after` への呼び出しの種類。
///
/// # 契約
/// - 後: SWP_NOACTIVATE が無ければ [`Call::Bring`]、あれば後ろの窓の行き先。HWND_TOPMOST・HWND_NOTOPMOST と他の旗は `None` @test(sake::guests activate::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
const fn front_call(after: u32, flags: u32, given: [i32; 4]) -> Option<Call> {
    match (flags, after) {
        (_, HWND_TOPMOST | HWND_NOTOPMOST) => None,
        (reorder::RAISE, _) => Some(Call::Bring { given }),
        (reorder::ORDER, HWND_TOP) => Some(Call::Order { to: To::Top, given }),
        (reorder::ORDER, HWND_BOTTOM) => Some(Call::Order { to: To::Bottom, given }),
        (reorder::ORDER, above) => Some(Call::Order { to: To::Under(Hwnd(above)), given }),
        _ => None,
    }
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウの [`super::across::set_window_pos`] の拒むもの、(見えない親の同じ親のコントロール同士の重ね順、枠を変える組、[`move_shown`]・[`super::moving::move_hidden`]・[`super::reshape::reshape`]・[`show_quiet`]・[`move_dialog`]・[`hidden::replace`]・[`make_topmost`]・[`place_hidden`]・[`reveal::reveal`] の組の他の) HWND_NOTOPMOST 以外の Z 順、SWP_NOMOVE・SWP_NOCOPYBITS・SWP_SHOWWINDOW 以外の組、見えるか枠の無いウィンドウ、他のアプリが前面か活性のウィンドウがあるときなら `End`
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE、WM_DESTROY を送り始めた DestroyWindow のウィンドウと木から外したウィンドウは ERROR_INVALID_PARAMETER で FALSE @test(sake::guests destroynest::the_default_host_matches_windows)。画面の外で準備する形は [`offscreen`]。見えない親のコントロールを同じ親のコントロールの次に置く SWP_NOSIZE | SWP_NOMOVE | SWP_NOOWNERZORDER は何も送らずに重ね順だけを替えて TRUE (guest/richedit.golden の order)。SWP_NOZORDER は [`move_shown`]、[`MOVE_FLAGS`] は見えれば [`super::reshape::reshape`] (SWP_NOMOVE と SWP_NOSIZE を足したものも)、隠れていれば [`super::moving::move_hidden`] ([`super::moving::SLIDE_FLAGS`] も)、[`reveal::REVEAL_FLAGS`] は [`reveal::reveal`]、[`SHOW_QUIET`] は [`show_quiet`]、見える持ち主つきのフォームの HWND_TOP は [`super::form::raise`]。他は移す先の長方形 (今の左上と `cx`・`cy`) を覚え、大きさを変えて見せ、前面にせずに活性にする Windows と同じ順の列を始めて TRUE @test(the_sdlwindow_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Hwnd, Coord, Coord, Extent, Extent, Flags)) -> Result<Reply, End>)]
fn set_window_pos(ctx: &mut Ctx<'_, '_, User>, (hwnd, after, x, y, cx, cy, flags): (Hwnd, Hwnd, Coord, Coord, Extent, Extent, Flags)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetWindowPos";
    let words = [after.0, x.0.cast_unsigned(), y.0.cast_unsigned(), cx.0.cast_unsigned(), cy.0.cast_unsigned(), flags.0];
    let window = match super::api::window_or_fail(ctx, hwnd.0, FALSE)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let (thread, life) = (window.thread, window.life);
    if matches!(life, super::Life::Destroying | super::Life::Freeing) {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if thread != at.thread {
        // 子を同じ親の中で並べ替えるだけなら、メッセージの行き先の他は自分のスレッドの子と同じ (Windows 実機 guest/childback.golden)。
        if let (super::Family::Child { parent, .. }, Some(super::child::arrange::Arrangement::Reorder(super::child::arrange::Slot::Top | super::child::arrange::Slot::Bottom))) = (ctx.dll().window(hwnd.0).ok_or(unsupported(API, User32Case::MissingWindow))?.family, super::child::arrange::arrangement(after.0, flags.0)) {
            super::across::same_process(ctx, API, thread)?;
            return super::child::arrange::arrange(ctx, hwnd, parent, words);
        }
        return super::across::set_window_pos(ctx, thread, hwnd, after.0, [x.0, y.0, cx.0, cy.0], flags.0);
    }
    ctx.dll().refuse_minimized(API, hwnd)?;
    // 見えないダイアログの中のコントロールの重ね順だけを替える (Windows 実機 guest/richedit.golden の order)。
    if flags.0 == super::control::order::REORDER_FLAGS
        && let (Some(control), Some(sibling)) = (super::control::own_control(ctx.dll(), hwnd), super::control::own_control(ctx.dll(), after))
        && let Some(parent) = super::control::order::reorderable(ctx.dll(), control, sibling)
    {
        super::control::order::reorder(ctx, parent, control, sibling)?;
        return Ok(Reply::Return(TRUE));
    }
    if let super::Family::Child { parent, .. } = ctx.dll().window(hwnd.0).ok_or(unsupported(API, User32Case::MissingWindow))?.family {
        return super::child::arrange::arrange(ctx, hwnd, parent, words);
    }
    if let Some(call) = front_call(after.0, flags.0, [x.0, y.0, cx.0, cy.0])
        && crate::input::front::applies(ctx.dll(), hwnd)
    {
        return crate::input::front::start(ctx, API, hwnd, call, Done::Value(TRUE));
    }
    if reorder::applies(ctx.dll(), hwnd, after.0, flags.0) {
        return reorder::reorder(ctx, API, hwnd, after.0, flags.0);
    }
    if let Some(request) = frame_request(after.0, flags.0, ctx.dll().standing(hwnd)) {
        if ctx.dll().window(hwnd.0).is_some_and(super::Window::visible) {
            if after.0 == HWND_TOP {
                ctx.dll_mut().raise(hwnd);
                ctx.dll_mut().fronted(hwnd, Lift::Alone);
            }
            return reframe::reframe_shown(ctx, hwnd, request);
        }
        if after.0 == HWND_TOP && flags.0 != SWP_FRAME {
            ctx.dll_mut().lifted(hwnd, if flags.0 == REFRAME_KEEP_OWNER { Lift::Alone } else { Lift::Group });
        }
        return super::menu::set::reframe(ctx, API, hwnd.0, request);
    }
    if let Some(shape) = offscreen::shape(after.0, flags.0) {
        return offscreen::place(ctx, hwnd, shape, [x.0, y.0, cx.0, cy.0]);
    }
    if flags.0 == PLACE_FRAMED {
        return place_framed(ctx, hwnd, [x.0, y.0, cx.0, cy.0]);
    }
    let given = [x.0, y.0, cx.0, cy.0];
    if (flags.0 == SWP_NOZORDER | SWP_NOSIZE || after.0 == HWND_TOP && flags.0 == SWP_NOSIZE) && matches!(ctx.dll().window(hwnd.0).map(|window| &window.role), Some(super::Role::Dialog(_))) {
        return move_dialog(ctx, hwnd, given, flags.0);
    }
    // 題名の欄とメニューの行のあるポップアップ (体験版 4025) と、重なるウィンドウ (DXUT) は、送る列が違う。
    let popup = flags.0 == 0 && ctx.dll().window(hwnd.0).is_some_and(|window| window.style & super::frame::WS_POPUP != 0);
    if let Some(order) = hidden::Order::of(after.0).filter(|_| popup) {
        return hidden::replace(ctx, hwnd, order, given);
    }
    match flags.0 {
        SWP_NOZORDER => return move_shown(ctx, hwnd, given),
        MOVE_FLAGS | super::reshape::SIZE_FLAGS | super::reshape::STAY_FLAGS if ctx.dll().window(hwnd.0).is_some_and(super::Window::visible) => return super::reshape::reshape(ctx, hwnd.0, given, flags.0),
        MOVE_FLAGS => return super::moving::move_hidden(ctx, API, hwnd, given, MOVE_FLAGS),
        super::moving::SLIDE_FLAGS if ctx.dll().window(hwnd.0).is_some_and(|window| !window.visible()) => return super::moving::move_hidden(ctx, API, hwnd, given, super::moving::SLIDE_FLAGS),
        SHOW_QUIET => return show_quiet(ctx, hwnd, given),
        _ => {}
    }
    // 前面の組のもう一番前の活性のフォームは、組の全てではなく持ち主だけへ知らせる ([`super::form::raise`])。
    if after.0 == HWND_TOP && ctx.dll().desktop.activation.behind() && (flags.0 == SWP_NOSIZE | SWP_NOMOVE || flags.0 == SWP_ORDER_ONLY) {
        return super::group::bring_to_top(ctx, hwnd, flags.0 == SWP_ORDER_ONLY);
    }
    if after.0 == HWND_TOPMOST && flags.0 == SWP_ORDER_ONLY {
        return make_topmost(ctx, hwnd);
    }
    if flags.0 == super::destroy::SWP_HIDE {
        return hide::hide(ctx, hwnd);
    }
    let window = ctx.dll().window(hwnd.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if let super::Family::Owned { owner } = window.family
        && window.visible()
        && (after.0, flags.0) == (HWND_TOP, super::form::FRONT)
    {
        return super::form::raise(ctx, hwnd, owner, given);
    }
    if after.0 != HWND_NOTOPMOST {
        return Err(unsupported(API, User32Case::OtherZOrder));
    }
    if flags.0 == reveal::REVEAL_FLAGS {
        return reveal::reveal(ctx, hwnd, given);
    }
    if let Some(shape) = hidden_shape(flags.0) {
        return place_hidden(ctx, hwnd, given, shape);
    }
    if flags.0 != SWP_NOMOVE | SWP_NOCOPYBITS | SWP_SHOWWINDOW {
        return Err(unsupported(API, User32Case::OtherSetWindowPosFlags));
    }
    if window.visible() || window.window == window.client() {
        return Err(unsupported(API, User32Case::VisibleOrFrameless));
    }
    if !ctx.dll().desktop.activation.other_app_front() {
        return Err(unsupported(API, User32Case::ForegroundOrActiveElsewhere));
    }
    let handle = hwnd;
    let origin = window.window;
    let target = Rect { left: origin.left, top: origin.top, right: origin.left.saturating_add(cx.0), bottom: origin.top.saturating_add(cy.0) };
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| sending(handle, message, wparam, lparam, check);
    let mut steps = vec![
        changing(handle, given, flags.0),
        send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_CALC }, Check::CalcSize(handle)),
        Step::Effect(Effect::Show(handle)),
    ];
    steps.extend(super::input::activated_steps(handle, super::input::Place::Behind, super::input::Focused::Settled));
    steps.extend([
        send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
        send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_PLACED }, Check::Nothing),
        Step::Effect(Effect::Arranged),
    ]);
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// # 契約
/// - 拒む: [`set_window_pos`] の HWND_TOP と SWP_NOSIZE | SWP_NOMOVE の拒むもの
/// - 後: その SetWindowPos と同じ (Windows の説明の通り) @test(sake::guests zorder::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set_window_pos`] の失敗
///
/// 篩型で絞らない: ハンドルはどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn bring_window_to_top(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    set_window_pos(ctx, (hwnd, Hwnd(0), Coord(0), Coord(0), Extent(0), Extent(0), Flags(reorder::RAISE)))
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
    if !window.visible() || !matches!(window.role, super::Role::Dialog(_)) || window.ex_style & WS_EX_TOPMOST != 0 {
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
    if window.visible() || (current.left, current.top) == (left, top) {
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
    let mut steps = vec![send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after, rect, flags }))];
    steps.extend(super::input::activated_steps(handle, super::input::Place::Behind, super::input::Focused::Settled));
    // 活性にした直後 (初めの WM_WINDOWPOSCHANGING・Z 順の WM_WINDOWPOSCHANGING・活性化の段の後) に動く。
    steps.splice(3..3, std::iter::once(Step::Effect(Effect::Slide(handle))).chain(ordered));
    steps.push(send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after, flags: flags | SWP_NOREDRAW | seq::SWP_NOCLIENTSIZE }));
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// 隠れた重なるウィンドウへの SetWindowPos(HWND_NOTOPMOST) の形 (DXUT。Windows 実機 guest/dxutwin.golden の move と show)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HiddenPlace {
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
pub(crate) const fn hidden_shape(flags: u32) -> Option<HiddenPlace> {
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
pub(super) const fn sending(hwnd: Hwnd, message: u32, wparam: Param, lparam: Param, check: Check) -> Step {
    Step::Send(Send { hwnd, message, wparam, lparam, check })
}

/// WM_WINDOWPOSCHANGING を送る段。
///
/// # 契約
/// - 後: WINDOWPOS の値をそのまま渡す段 @test(sake::guests swpmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (写すだけ)
pub(super) const fn positioning(hwnd: Hwnd, after: u32, rect: [i32; 4], flags: u32) -> Step {
    sending(hwnd, WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd, after, rect, flags }), Check::Nothing)
}

/// 左上と大きさ `rect` の長方形。
///
/// # 契約
/// - 後: 右と下は左と上に幅と高さを足した値 (32 ビットで回る) @test(sake::guests swpmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (回る足し算)
pub(super) const fn spanned([left, top, cx, cy]: [i32; 4]) -> Rect {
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
    if window.visible() || window.style & super::frame::WS_CAPTION != super::frame::WS_CAPTION || window.style & (super::frame::WS_POPUP | WS_CHILD) != 0 {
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
            steps.extend(super::input::activated_steps(handle, super::input::Place::Behind, super::input::Focused::Settled));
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
const fn changing(handle: Hwnd, rect: [i32; 4], flags: u32) -> Step {
    positioning(handle, OTHER_APP_WINDOW, rect, flags)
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
pub(crate) const fn shown_move_case(presence: Presence, style: u32, menu: bool, client_empty: bool, unchanged: bool) -> Result<ShownMove, User32Case> {
    if matches!(presence, Presence::Hidden) {
        return Err(User32Case::PosMoveHidden);
    }
    if style & super::frame::WS_CAPTION != super::frame::WS_CAPTION || style & (super::frame::WS_POPUP | super::family::WS_CHILD) != super::frame::WS_POPUP || menu {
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
pub(crate) enum ShownMove {
    /// 今の長方形と同じ: WM_WINDOWPOSCHANGING だけを送り、最後のエラーは変えない。
    Same,
    /// 新しい長方形に置く。
    Placed,
}

/// ウィンドウが見えるか、見えて活性か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Presence {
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
    let presence = match (window.visible(), ctx.dll().desktop.activation.active() == Some(handle)) {
        (false, _) => Presence::Hidden,
        (true, false) => Presence::Inactive,
        (true, true) => Presence::Active,
    };
    let target = spanned(rect);
    let shape = shown_move_case(presence, window.style, window.menu.is_some(), window.client().is_empty(), target == window.window).map_err(|case| unsupported(API, case))?;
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
/// SWP_NOACTIVATE。
const SWP_NOACTIVATE: u32 = 0x0010;
/// 隠れたウィンドウを動かした WM_WINDOWPOSCHANGED の旗 (MOVE_FLAGS に SWP_NOREDRAW)。
pub(super) const MOVED_HIDDEN: u32 = MOVE_FLAGS | SWP_NOREDRAW;
/// 活性にせずに見せる SetWindowPos の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW)。
pub(super) const SHOW_QUIET: u32 = SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW;
/// [`SHOW_QUIET`] で見せた WM_WINDOWPOSCHANGED の旗 (SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE と、見えるようになった印。Windows 実機)。
const SHOWN_QUIET: u32 = SHOW_QUIET | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE | 0x1000_0000;

/// ウィンドウの長方形の変わり方と、送る WINDOWPOS の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Relocation {
    /// 変わらない: 他には何も送らない。
    Same,
    /// 位置だけが変わる: WM_NCCALCSIZE を送らずに WM_WINDOWPOSCHANGED (旗 `placed`)。
    Moved {
        /// WM_WINDOWPOSCHANGED の旗。
        placed: u32,
    },
    /// 大きさが変わる: WM_NCCALCSIZE (旗 `calc`) と WM_WINDOWPOSCHANGED (旗 `placed` に、変わらなかったクライアントの旗)。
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
/// - 後: どちらも変わらなければ `Same`。WM_WINDOWPOSCHANGED の旗は `base` に、大きさが変わらなければ SWP_NOSIZE と SWP_NOCLIENTSIZE、位置が変わらなければ SWP_NOMOVE を足したもの (大きさが変わるときのクライアントの旗は、送るときに [`Param::Reshaped`] が足す)。WM_NCCALCSIZE の旗はその旗に SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE を足したもの (Windows 実機 guest/flatsb.golden の place・guest/formmove.golden) @test(sake::guests flatsb::the_default_host_matches_windows) @test(sake::guests formmove::the_default_host_matches_windows) @kani(user_relocation)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを足すだけ)
pub(crate) const fn relocation(base: u32, moved: bool, sized: bool) -> Relocation {
    match (moved, sized) {
        (false, false) => Relocation::Same,
        (true, false) => Relocation::Moved { placed: base | SWP_NOSIZE | seq::SWP_NOCLIENTSIZE },
        (false, true) => {
            let placed = base | SWP_NOMOVE;
            Relocation::Sized { calc: placed | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE, placed }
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
pub(crate) const fn quiet_show_case(style: u32, menu: bool, empty: bool, alone: bool) -> Result<(), User32Case> {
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
    let alone = ctx.dll().windows.keys().all(|other| *other == handle || !super::family::shown(ctx.dll(), *other));
    quiet_show_case(window.style, window.menu.is_some(), window.window.size() == (0, 0), alone).map_err(|case| unsupported(API, case))?;
    let visible = window.visible();
    let mut steps = vec![positioning(handle, HWND_TOP, given, SHOW_QUIET)];
    if !visible {
        steps.push(Step::Effect(Effect::ShowInPlace(handle)));
        steps.push(placed(handle, SHOWN_QUIET));
        steps.push(Step::AskIcons(handle));
    }
    let thread = ctx.at().thread;
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// # 契約
/// - 拒む: 無いウィンドウなら `End`
/// - 後: 自分と親から上の全てが見えれば TRUE、他 (IME のウィンドウも) は FALSE @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::wizard wizlong_matches_japanese_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn is_window_visible(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if ctx.dll().ime_windows.owner(hwnd.0).is_some() {
        return Ok(Reply::Return(FALSE));
    }
    ctx.dll().window(hwnd.0).ok_or(unsupported("IsWindowVisible", User32Case::MissingWindow))?;
    Ok(Reply::Return(u32::from(super::family::shown(ctx.dll(), hwnd))))
}

/// 様式に WS_MAXIMIZE があれば TRUE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn is_zoomed(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(unsupported("IsZoomed", User32Case::MissingWindow))?;
    Ok(Reply::Return(u32::from(window.style & super::frame::WS_MAXIMIZE != 0)))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`iconic_answer`] (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests ownedpop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn is_iconic(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    match super::api::window_or_fail(ctx, hwnd.0, FALSE)? {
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
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn get_parent(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    match super::api::window_or_fail(ctx, hwnd.0, 0)? {
        Ok(window) => Ok(Reply::Return(super::family::parent_answer(window.family, window.style))),
        Err(reply) => Ok(reply),
    }
}
