//! ShowWindow(SW_MAXIMIZE): 活性のウィンドウを最大化して見せる (Castle of the Winds の起動の順)。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_geom::Rect;
use sake_user32_core::zoomed::{Frame, zoomed};

use super::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::api::{OTHER_APP_WINDOW, WM_ERASEBKGND, WM_NCPAINT};
use crate::api::{WM_GETMINMAXINFO, WM_NCCALCSIZE};
use crate::family::WS_CHILD;
use crate::cases::User32Case;
use crate::frame::{WS_MAXIMIZEBOX, WS_POPUP, WS_THICKFRAME, WS_VISIBLE};
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::{Family, Hwnd, User};

/// SW_MAXIMIZE。
pub(super) const SW_MAXIMIZE: u32 = 3;
/// WM_WINDOWPOSCHANGING の旗: SWP_STATECHANGED | SWP_SHOWWINDOW | SWP_FRAMECHANGED。
const CHANGING: u32 = 0x8060;
/// WM_NCCALCSIZE の WINDOWPOS の旗: [`CHANGING`] に SWP_NOZORDER と SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE。
const CALCULATING: u32 = 0x9864;
/// WM_WINDOWPOSCHANGED の旗。
const CHANGED: u32 = 0x1000_8064;
/// 見えているウィンドウの WM_WINDOWPOSCHANGING の旗: SWP_STATECHANGED | SWP_FRAMECHANGED。
const VISIBLE_CHANGING: u32 = 0x8020;
/// 見えているウィンドウの WM_NCCALCSIZE の WINDOWPOS の旗。
const VISIBLE_CALCULATING: u32 = 0x9824;
/// 見えているウィンドウの WM_WINDOWPOSCHANGED の旗。
const VISIBLE_CHANGED: u32 = 0x8024;
/// 持ち主の Z 順の知らせの旗: SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE。
const OWNER_ORDERED: u32 = 0x13;

/// ウィンドウ `handle` の最大化の縁と、画面の全体にその縁を足した長方形。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反、測っていない様式の縁なら `End`
fn over_screen(ctx: &Ctx<'_, '_, User>, handle: Hwnd) -> Result<(Frame, Rect<i32>), End> {
    const API: &str = "ShowWindow";
    let era = crate::frame::era(API, ctx.core())?;
    let user = ctx.dll();
    let window = user.window(handle.0).ok_or(state("最大化するウィンドウが無い"))?;
    let frame = Frame(crate::frame::window_insets(API, era, window, user.roles.of(handle))?.border);
    let (width, height) = user.desktop.screen().size();
    Ok((frame, zoomed(Rect { left: 0, top: 0, right: width, bottom: height }, frame)))
}

/// 隠れたウィンドウ `handle` を最大化して見せる。Windows 実機 (guest/showmax.golden) の順: WM_GETMINMAXINFO、(最後のエラーを
/// 0 に)、WM_WINDOWPOSCHANGING (画面の大きさに縁を足した長方形)、作業の領域に縁を足した長方形の WM_NCCALCSIZE、
/// WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED (既定の処理が WM_MOVE と WM_SIZE の SIZE_MAXIMIZED を送る)、
/// WM_UAHINITMENU。WM_SHOWWINDOW と活性化は送らない。
///
/// # 契約
/// - 拒む: 活性でなくフォーカスがあるか他のアプリの後ろの、持ち主か WS_VISIBLE の子のある、メニューの行の無い、WM_SIZE を送った後の、大きさを変える枠か最大化のボタンの無いウィンドウなら `End`
/// - 後: 上の列を始めて 0 (前は隠れていた) @test(sake::guests showmax::the_default_host_matches_windows)
pub(super) fn show(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd) -> Result<Reply, End> {
    const API: &str = "ShowWindow";
    let thread = ctx.at().thread;
    let user = ctx.dll();
    let window = user.window(handle.0).ok_or(state("最大化するウィンドウが無い"))?;
    let shown_child = window.children.iter().any(|child| user.window(child.0).is_some_and(|child| child.style & (WS_CHILD | WS_VISIBLE) == WS_CHILD | WS_VISIBLE));
    let boxed = window.style & (WS_THICKFRAME | WS_MAXIMIZEBOX) == WS_THICKFRAME | WS_MAXIMIZEBOX;
    let plain = window.family == Family::Top && user.bars.has(handle) && window.size_pending && boxed && !shown_child;
    let held = user.queues.get(&thread).and_then(|queue| queue.focus.hwnd()).is_some();
    let activation = &user.desktop.activation;
    if !plain || held || activation.active() != Some(handle) || activation.behind() {
        return Err(unsupported(API, User32Case::MaximizeOtherWindow));
    }
    let (frame, all) = over_screen(ctx, handle)?;
    let work = crate::spi::work_area(ctx.dll().desktop.screen()).ok_or(unsupported(API, User32Case::UnmeasuredWorkArea))?;
    let placed = zoomed(work, frame);
    if let Some(window) = ctx.dll_mut().windows.get_mut(handle) {
        window.size_pending = false;
    }
    ctx.dll_mut().placing.insert(handle, placed);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let steps = vec![
        send(WM_GETMINMAXINFO, Param::Value(0), Param::MinMax(handle), Check::DefaultMinMax(handle)),
        Step::Succeed,
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after: OTHER_APP_WINDOW, rect: seq::position(all), flags: CHANGING }), Check::Nothing),
        send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: OTHER_APP_WINDOW, flags: CALCULATING }, Check::CalcSize(handle)),
        Step::Effect(Effect::Zoom(handle)),
        Step::Effect(Effect::Show(handle)),
        send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::FramePainted(handle)),
        send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: CHANGED }, Check::Nothing),
        crate::menu::init::init_step(handle),
        Step::Effect(Effect::Arranged),
    ];
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 見えている活性の、持ち主のあるポップアップ `handle` を画面の全体に最大化する。Windows 実機 (guest/showpopmax.golden) の順:
/// WM_GETMINMAXINFO、(最後のエラーを 0 に)、WM_WINDOWPOSCHANGING と WM_NCCALCSIZE (画面の大きさに縁を足した長方形)、
/// 持ち主の WM_WINDOWPOSCHANGING (ポップアップの後ろ)、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED。
///
/// # 契約
/// - 前: `hwnd` は呼んだスレッドの持ち主 `owner` のある見えているウィンドウ @caller
/// - 拒む: ポップアップでない、大きさを変える枠かメニューの行がある、WM_SIZE をまだ送っていない、活性でないか他のアプリの後ろのウィンドウなら `End`
/// - 後: 上の列を始めて、前から見えていたと返す @test(sake::guests showpopmax::the_default_host_matches_windows)
pub(super) fn popup(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, owner: Hwnd) -> Result<Reply, End> {
    const API: &str = "ShowWindow";
    let thread = ctx.at().thread;
    let user = ctx.dll();
    let window = user.window(handle.0).ok_or(state("最大化するウィンドウが無い"))?;
    let bare = window.style & WS_POPUP != 0 && window.style & WS_THICKFRAME == 0 && !user.bars.has(handle) && !window.size_pending;
    let activation = &user.desktop.activation;
    if !bare || activation.active() != Some(handle) || activation.behind() {
        return Err(unsupported(API, User32Case::MaximizeOtherWindow));
    }
    let (_, all) = over_screen(ctx, handle)?;
    ctx.dll_mut().placing.insert(handle, all);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let steps = vec![
        send(WM_GETMINMAXINFO, Param::Value(0), Param::MinMax(handle), Check::DefaultMinMax(handle)),
        Step::Succeed,
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after: OTHER_APP_WINDOW, rect: seq::position(all), flags: VISIBLE_CHANGING }), Check::Nothing),
        send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: OTHER_APP_WINDOW, flags: VISIBLE_CALCULATING }, Check::CalcSize(handle)),
        Step::Effect(Effect::Zoom(handle)),
        // 見えているウィンドウも、大きさが変わると子と一緒に全体を描き直す。
        Step::Effect(Effect::ShowFamily(handle)),
        crate::group::positioning(owner, handle.0, OWNER_ORDERED),
        send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::FramePainted(handle)),
        send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: VISIBLE_CHANGED }, Check::Nothing),
        Step::Effect(Effect::Arranged),
    ];
    seq::run(ctx, thread, steps, Done::Value(1))
}
