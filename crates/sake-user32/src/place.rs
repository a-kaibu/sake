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
pub(crate) mod states;
mod reorder;
mod framed;
pub(crate) mod hidden;
mod hide;
pub(crate) mod reframe;
pub(crate) mod style;
pub(crate) mod visible;

pub use self::fit::fit_client;

use sake_user32_core::windowstate;
use sake_user32_core::insets;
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
use super::seq::{self, Check, Done, Param, Send, Step, WindowPos};
use super::stacking::{Lift, Standing};
use super::{Hwnd, Rect};
use self::framed::{PLACE_FRAMED, place_framed};
use sake::end::End;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::error::WinError;
use sake::win::Reply;
pub(super) use self::asked::{asking, requested};

mod behind;
mod dialogs;
mod offscreen;
pub(crate) mod reveal;
mod shown;
mod unshown;
#[cfg(kani)]
mod proofs;

pub(crate) use sake_user32_core::setpos::{HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST};
use sake_user32_core::setpos::{Activation, Asked, Framing, Raising, Route, SWP_ORDER_ONLY, Seen, Shown, Surface, route};
pub(super) use sake_user32_core::setpos::{MOVE_FLAGS, MOVED_HIDDEN, SHOW_QUIET, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOREDRAW, SWP_NOSIZE, SWP_NOZORDER};
use sake_user32_core::setpos::{HiddenPlace, Popup, Quiet, SHOW_KEEP_SIZE, SWP_NOCOPYBITS, SWP_SHOWWINDOW, ShownMove, quiet_show_case, shown_move_case};
pub(crate) use sake_user32_core::setpos::Presence;

/// ウィンドウを置く関数。
pub static APIS: [Api; 7] = [
    row!(User32, "SetWindowPos", portable set_window_pos),
    row!(User32, "BringWindowToTop", portable bring_window_to_top),
    row!(User32, "MoveWindow", portable move_window),
    row!(User32, "IsWindowVisible", pure(states::window_state) windowstate::is_window_visible, crate::frame::FirstUse::SIZED),
    row!(User32, "IsZoomed", pure(states::window_state) windowstate::is_zoomed),
    row!(User32, "IsIconic", pure(states::window_state) windowstate::is_iconic),
    row!(User32, "GetParent", pure(states::window_state) windowstate::get_parent, crate::frame::FirstUse::SIZED),
];

/// WS_EX_TOPMOST。
pub(crate) const WS_EX_TOPMOST: u32 = 0x0000_0008;
/// HWND_BOTTOM。
const HWND_BOTTOM: u32 = 1;
/// 枠を変える SetWindowPos の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_FRAMECHANGED)。
const REFRAME: u32 = 0x0033;
/// 持ち主の Z 順を変えない枠を変える SetWindowPos の旗 (REFRAME | SWP_NOOWNERZORDER)。
const REFRAME_KEEP_OWNER: u32 = REFRAME | 0x0200;
/// 隠れたウィンドウの Z 順の WM_WINDOWPOSCHANGED の旗 (Windows 実機 guest/dxmenu.golden の move)。
const SWP_ZORDER_HIDDEN: u32 = super::input::SWP_ZORDER_CHANGED | SWP_NOREDRAW;
/// 左上も大きさも変えずに見せた WM_WINDOWPOSCHANGED の旗 (guest/dxutwin.golden の show)。
const SHOWN_IN_PLACE: u32 = 0x1000_0000 | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE | SHOW_KEEP_SIZE | SWP_NOMOVE;
/// WM_NCCALCSIZE の WINDOWPOS の flags (SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE が付く。Windows 実機)。
const SWP_CALC: u32 = 0x0000_1942;
/// WM_WINDOWPOSCHANGED の flags (Windows 実機)。
const SWP_PLACED: u32 = 0x1000_1142;
/// WM_NCCALCSIZE・WM_NCPAINT・WM_ERASEBKGND。
pub(super) use sake_user32_core::wm::WM_NCCALCSIZE;
pub(super) use sake_user32_core::wm::WM_NCPAINT;
pub(super) use sake_user32_core::wm::WM_ERASEBKGND;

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
pub(crate) const fn frame_request(after: u32, flags: u32, standing: Standing) -> Option<Reframe> {
    let (kept, cleared) = match (after, flags) {
        (HWND_NOTOPMOST, REFRAME_KEEP_OWNER) => (true, false),
        (HWND_TOP, REFRAME_KEEP_OWNER) => (standing.front, false),
        (HWND_TOP, REFRAME) => (standing.front && !standing.grouped, standing.grouped),
        (HWND_TOP | HWND_BOTTOM | HWND_TOPMOST | HWND_NOTOPMOST, SWP_FRAME) => return Some(Reframe::unordered(after)),
        _ => return None};
    let placed = flags | SWP_NOREDRAW | if kept { SWP_NOZORDER } else { 0 };
    Some(Reframe { requested: flags, after: OTHER_APP_WINDOW, calc: placed | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE, placed, cleared })
}

/// 位置と大きさを替えない SetWindowPos (`flags` が SWP_NOSIZE | SWP_NOMOVE と、あれば SWP_NOACTIVATE) の、後ろの窓
/// `after` への呼び出しの種類。
///
/// # 契約
/// - 後: SWP_NOACTIVATE が無ければ [`Call::Bring`]、あれば後ろの窓の行き先。HWND_TOPMOST・HWND_NOTOPMOST と他の旗は `None` @test(sake::guests activate::the_default_host_matches_windows)
const fn front_call(after: u32, flags: u32, given: [i32; 4]) -> Option<Call> {
    match (flags, after) {
        (_, HWND_TOPMOST | HWND_NOTOPMOST) => None,
        (reorder::RAISE, _) => Some(Call::Bring { given }),
        (reorder::ORDER, HWND_TOP) => Some(Call::Order { to: To::Top, given }),
        (reorder::ORDER, HWND_BOTTOM) => Some(Call::Order { to: To::Bottom, given }),
        (reorder::ORDER, above) => Some(Call::Order { to: To::Under(Hwnd(above)), given }),
        _ => None}
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウの [`super::across::set_window_pos`] の拒むもの、(見えない親の同じ親のコントロール同士の重ね順、枠を変える組、[`move_shown`]・[`super::moving::move_hidden`]・[`super::reshape::reshape`]・[`show_quiet`]・[`move_dialog`]・[`hidden::replace`]・[`make_topmost`]・[`place_hidden`]・[`reveal::reveal`] の組の他の) HWND_NOTOPMOST 以外の Z 順、SWP_NOMOVE・SWP_NOCOPYBITS・SWP_SHOWWINDOW 以外の組、見えるか枠の無いウィンドウ、他のアプリが前面か活性のウィンドウがあるときなら `End`
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE、WM_DESTROY を送り始めた DestroyWindow のウィンドウと木から外したウィンドウは ERROR_INVALID_PARAMETER で FALSE @test(sake::guests destroynest::the_default_host_matches_windows)。画面の外で準備する形は [`offscreen`]。見えない親のコントロールを同じ親のコントロールの次に置く SWP_NOSIZE | SWP_NOMOVE | SWP_NOOWNERZORDER は何も送らずに重ね順だけを替えて TRUE (guest/richedit.golden の order)。SWP_NOZORDER は [`move_shown`]、[`MOVE_FLAGS`] は見えれば [`super::reshape::reshape`] (SWP_NOMOVE と SWP_NOSIZE を足したものも)、隠れていれば [`super::moving::move_hidden`] ([`super::moving::SLIDE_FLAGS`] も)、[`reveal::REVEAL_FLAGS`] は [`reveal::reveal`]、[`SHOW_QUIET`] は [`show_quiet`]、見える持ち主つきのフォームの HWND_TOP は [`super::form::raise`]。他は移す先の長方形 (今の左上と `cx`・`cy`) を覚え、大きさを変えて見せ、前面にせずに活性にする Windows と同じ順の列を始めて TRUE @test(sake::translated guest::sdlwindow::the_translated_run_matches_windows)
/// - 順序: 移す先を覚えてから列を始める
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Hwnd, Coord, Coord, Extent, Extent, Flags)) -> Result<Reply, End>)]
fn set_window_pos(ctx: &mut Ctx<'_, '_, User>, (hwnd, after, x, y, cx, cy, flags): (Hwnd, Hwnd, Coord, Coord, Extent, Extent, Flags)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetWindowPos";
    let words = [after.0, x.0.cast_unsigned(), y.0.cast_unsigned(), cx.0.cast_unsigned(), cy.0.cast_unsigned(), flags.0];
    let window = match super::api::window_or_fail(ctx, hwnd.0, FALSE)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply)};
    let (thread, life) = (window.thread, window.life);
    if matches!(life, super::Life::Destroying | super::Life::Freeing) {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if thread != at.thread {
        // 子を同じ親の中で並べ替えるだけなら、メッセージの行き先の他は自分のスレッドの子と同じ (Windows 実機 guest/childback.golden)。
        if let (super::Family::Child { parent, .. }, Some(super::child::arrange::Arrangement::Reorder(super::child::arrange::Slot::Top | super::child::arrange::Slot::Bottom))) = (ctx.dll().window(hwnd.0).ok_or(unsupported(API, User32Case::MissingWindow))?.family, super::child::arrange::arrangement(sake_user32_core::order::Asked { after: after.0, flags: flags.0 })) {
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
    let window = ctx.dll().window(hwnd.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let seen = seen(ctx.dll(), hwnd, window);
    match route(Asked { after: after.0, flags: flags.0 }, seen).map_err(|case| unsupported(API, case))? {
        Route::PlaceFramed => place_framed(ctx, hwnd, given),
        Route::MoveDialog => dialogs::move_dialog(ctx, hwnd, given, flags.0),
        Route::ReplacePopup(order) => hidden::replace(ctx, hwnd, order, given),
        Route::MoveShown => shown::move_shown(ctx, hwnd, given),
        Route::Reshape => super::reshape::reshape(ctx, hwnd.0, given, flags.0, true),
        Route::MoveHidden { flags } => super::moving::move_hidden(ctx, API, hwnd, given, flags, None),
        Route::ShowQuiet => shown::show_quiet(ctx, hwnd, given),
        Route::BringToTop(raising) => super::group::bring_to_top(ctx, hwnd, raising == Raising::Quiet),
        Route::MakeTopmost => dialogs::make_topmost(ctx, hwnd),
        Route::Hide => hide::hide(ctx, hwnd),
        Route::RaiseForm { owner } => super::form::raise(ctx, hwnd, owner, given),
        Route::Reveal => reveal::reveal(ctx, hwnd, given),
        Route::PlaceHidden(shape) => unshown::place_hidden(ctx, hwnd, given, shape),
        Route::ShowBehind => behind::show_behind(ctx, hwnd, given, sake_geom::Size { width: cx.0, height: cy.0 })}
}

/// 行き先を決める `window` の様子。
fn seen(user: &User, hwnd: Hwnd, window: &super::Window) -> Seen {
    let activation = &user.desktop.activation;
    Seen {
        shown: if window.visible() { Shown::Visible } else { Shown::Hidden },
        surface: if matches!(user.roles.of(hwnd), super::Role::Dialog(_)) { Surface::Dialog } else { Surface::Window },
        style: window.style,
        owner: if let super::Family::Owned { owner } = window.family { Some(owner) } else { None },
        framing: if window.window == window.client() { Framing::Frameless } else { Framing::Framed },
        activation: if activation.behind() {
            Activation::Behind
        } else if activation.other_app_front() {
            Activation::OtherAppFront
        } else {
            Activation::Own
        }}
}

/// # 契約
/// - 拒む: [`set_window_pos`] の HWND_TOP と SWP_NOSIZE | SWP_NOMOVE の拒むもの
/// - 後: その SetWindowPos と同じ (Windows の説明の通り) @test(sake::guests zorder::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`set_window_pos`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn bring_window_to_top(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    set_window_pos(ctx, (hwnd, Hwnd(0), Coord(0), Coord(0), Extent(0), Extent(0), Flags(reorder::RAISE)))
}

/// ウィンドウ `hwnd` へ送る段。
///
/// # 契約
/// - 後: メッセージと引数と答えの見方をそのまま持つ段 @test(sake::guests swpmove::the_default_host_matches_windows)
pub(super) const fn sending(hwnd: Hwnd, message: u32, wparam: Param, lparam: Param, check: Check) -> Step {
    Step::Send(Send { hwnd, message, wparam, lparam, check })
}

/// WM_WINDOWPOSCHANGING を送る段。
///
/// # 契約
/// - 後: WINDOWPOS の値をそのまま渡す段 @test(sake::guests swpmove::the_default_host_matches_windows)
pub(super) const fn positioning(hwnd: Hwnd, after: u32, rect: [i32; 4], flags: u32) -> Step {
    sending(hwnd, WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd, after, rect, flags }), Check::Nothing)
}

/// 左上と大きさ `rect` の長方形。
///
/// # 契約
/// - 後: 右と下は左と上に幅と高さを足した値 (32 ビットで回る) @test(sake::guests swpmove::the_default_host_matches_windows)
pub(super) const fn spanned([left, top, cx, cy]: [i32; 4]) -> Rect {
    insets::wrapped(sake_geom::Point { x: left, y: top }, sake_geom::Size { width: cx, height: cy })
}

/// 後ろの窓を他のアプリのウィンドウにした WM_WINDOWPOSCHANGING (`rect` は左、上、幅、高さ) の段。
///
/// # 契約
/// - 後: `handle` への段 @test(sake::guests swpmenu::the_default_host_matches_windows) @test(sake::guests sdlwindow::the_default_host_matches_windows)
const fn changing(handle: Hwnd, rect: [i32; 4], flags: u32) -> Step {
    positioning(handle, OTHER_APP_WINDOW, rect, flags)
}

/// 後ろの窓が NULL の WM_WINDOWPOSCHANGED (送るときの位置と大きさ、旗 `flags`) を送る段。
///
/// # 契約
/// - 後: 上の段 @test(sake::guests swpmove::the_default_host_matches_windows)
pub(super) const fn placed(hwnd: Hwnd, flags: u32) -> Step {
    Step::Send(Send { hwnd, message: WM_WINDOWPOSCHANGED, wparam: Param::Value(0), lparam: Param::Placed { hwnd, after: HWND_TOP, flags }, check: Check::Nothing })
}

