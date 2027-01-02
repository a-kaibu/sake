//! DXGI の鎖の全画面の窓。画面の解像度は替えず、様式から枠を除いて画面の全体に置き、最前面にする (戻すのはその逆)。
//!
//! Windows 実機 (guest/dxgiscreen.golden) の順: WM_DISPLAYCHANGE、様式と拡張の様式の書き換えの知らせ、最前面への SetWindowPos
//! (SWP_NOACTIVATE | SWP_FRAMECHANGED)、順位だけの WM_WINDOWPOSCHANGING。枠は投函したメッセージを取り出すときに作り直す。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{Hwnd as Window32, Span};
use sake::win::ctx::Ctx;
use sake::win::WinError;
use sake_user32_core::marks::Reframing;
use sake_user32_core::control::calc::Bit;

use crate::cases::User32Case;
use crate::defproc::{WM_STYLECHANGED, WM_STYLECHANGING};
use crate::desktop::desktop_rect;
use crate::family::listed;
use crate::frame::{self, WS_EX_TOPMOST};
use sake_user32_core::winframe::WS_EX_WINDOWEDGE;
use crate::input::WM_WINDOWPOSCHANGED;
use sake_user32_core::mapping::point_word;
use crate::place::{HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, WM_ERASEBKGND, WM_NCCALCSIZE, WM_NCPAINT, positioning, sending};
use crate::msg::Dispatcher;
use crate::seq::{self, Check, Done, Effect, Param, Send, Step};
use crate::{Hwnd, Rect, User, caption, create};

use super::fullscreen::{REMOVED, styled, tops};
use super::switch::WM_DISPLAYCHANGE;

/// SWP_NOACTIVATE | SWP_FRAMECHANGED。
const ENTER: u32 = SWP_NOACTIVATE | 0x0020;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE。
const ORDER: u32 = 0x0013;
/// 今の場所のまま枠を作り直す WM_WINDOWPOSCHANGING と WM_NCCALCSIZE の旗 (Windows 実機の値)。
const STANDING_CHANGING: u32 = 0x0100_1837;
/// その WM_WINDOWPOSCHANGED の旗。
const STANDING_CHANGED: u32 = 0x0100_0037;

/// 呼んだスレッドのものでないか、親があるか、隠れたか、メニューがあるウィンドウは拒む。
fn full_window(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, api: &'static str) -> Result<(u32, u32, Rect), End> {
    let window = ctx.dll().window(hwnd.0).ok_or(unsupported(api, User32Case::MissingWindow))?;
    if window.thread != ctx.thread() || !listed(window.family) || !window.visible() || ctx.dll().bars.has(hwnd) {
        return Err(unsupported(api, User32Case::FullScreenWindow));
    }
    Ok((window.style, window.ex_style, window.client()))
}

/// 呼んだスレッドの親の無いウィンドウの全てへの、画面の大きさの WM_DISPLAYCHANGE の段。
fn announced(ctx: &Ctx<'_, '_, User>, api: &'static str) -> Result<Vec<Step>, End> {
    let screen = desktop_rect(ctx.dll().desktop.screen());
    let size = Param::Value(point_word(sake_geom::Point { x: screen.right, y: screen.bottom }));
    Ok(tops(ctx, api)?.into_iter().map(|hwnd| Step::Send(Send { hwnd, message: WM_DISPLAYCHANGE, wparam: Param::Value(super::BITS), lparam: size, check: Check::Nothing })).collect())
}

/// 枠を計算して移す段。
const fn placing(hwnd: Hwnd, after: u32, flags: u32) -> Step {
    sending(hwnd, WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd, after, flags }, Check::CalcSize(hwnd))
}

/// 枠を塗らせる段。
const fn painted(hwnd: Hwnd) -> Step {
    sending(hwnd, WM_NCPAINT, Param::Repaint(hwnd), Param::Value(0), Check::Nothing)
}

/// 背景を塗らせる段。
const fn erased(hwnd: Hwnd) -> Step {
    sending(hwnd, WM_ERASEBKGND, Param::UpdateDc, Param::Value(0), Check::Erase(hwnd))
}

/// 移った後の WM_WINDOWPOSCHANGED の段。
const fn moved(hwnd: Hwnd, after: u32, flags: u32, since: Rect) -> Step {
    sending(hwnd, WM_WINDOWPOSCHANGED, Param::Value(0), Param::Reshaped { hwnd, after, flags, since }, Check::Nothing)
}

/// 今の場所のまま様式の枠を作り直す段 (D3D11CreateDeviceAndSwapChain で全画面の鎖を作るとき。Windows 実機 guest/dxgiscreen.golden)。
fn standing(hwnd: Hwnd, client: Rect) -> [Step; 6] {
    [
        Step::Effect(Effect::Unmoved(hwnd)),
        positioning(hwnd, 0, [0; 4], STANDING_CHANGING),
        placing(hwnd, 0, STANDING_CHANGING),
        painted(hwnd),
        erased(hwnd),
        moved(hwnd, 0, STANDING_CHANGED, client),
    ]
}

/// DXGI の鎖の窓 `hwnd` を全画面にする (`reframing` が 0 でなければ、様式の後に今の場所のまま枠を作り直す)。
///
/// # 契約
/// - 拒む: 呼んだスレッドのものでないか親のあるウィンドウ、隠れたウィンドウ、メニューのあるウィンドウ、他のスレッドの親の無いウィンドウがあれば `End`
/// - 後: 最後のエラーを変えずに列を始めて 0 @test(sake::guests dxgiscreen::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Window32, Span)) -> Result<Reply, End>)]
pub(super) fn occupy(ctx: &mut Ctx<'_, '_, User>, (handle, reframing): (Window32, Span)) -> Result<Reply, End> {
    const API: &str = "sake::Occupy";
    let hwnd = Hwnd(handle.0);
    let thread = ctx.thread();
    let (old, ex_style, client) = full_window(ctx, hwnd, API)?;
    let screen = desktop_rect(ctx.dll().desktop.screen());
    let mut steps = announced(ctx, API)?;
    let new = Bit { mask: REMOVED, on: false }.applied(old);
    let kept = sake_user32_core::restyle::edge_kept(sake_user32_core::template::Styles { style: new, ex_style });
    if frame::captioned(old) {
        create::post_rendering(ctx, thread, hwnd, false)?;
    }
    steps.extend(styled(hwnd, caption::GWL_STYLE, [old, new], Effect::Style { hwnd, value: new }));
    if reframing.0 != 0 {
        steps.extend(standing(hwnd, client));
    }
    steps.extend(styled(hwnd, caption::GWL_EXSTYLE, [kept, kept], Effect::ExStyle { hwnd, value: kept }));
    steps.push(Step::Effect(Effect::Placing { hwnd, rect: screen }));
    steps.push(positioning(hwnd, HWND_TOPMOST, [0, 0, screen.right, screen.bottom], ENTER));
    steps.push(placing(hwnd, HWND_TOPMOST, ENTER));
    steps.extend([Step::Effect(Effect::ExStyle { hwnd, value: kept | WS_EX_TOPMOST }), Step::Effect(Effect::Raise(hwnd))]);
    steps.extend([painted(hwnd), erased(hwnd), moved(hwnd, HWND_TOPMOST, ENTER, client), Step::Effect(Effect::ShowInPlace(hwnd)), positioning(hwnd, HWND_TOPMOST, [0; 4], ORDER), Step::Effect(Effect::Arranged)]);
    ctx.dll_mut().marks.set_reframing(hwnd, Reframing::Entered);
    ctx.set_last_error(WinError::SUCCESS)?;
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 全画面の前の、戻す窓の様式と拡張の様式と長方形 (左、上、幅、高さ)。
#[flux_rs::spec(fn(&mut Ctx<User>, (Window32, Span, Span, Span, Span, Span, Span)) -> Result<Reply, End>)]
pub(super) fn vacate(ctx: &mut Ctx<'_, '_, User>, (handle, style, ex_style, x, y, width, height): (Window32, Span, Span, Span, Span, Span, Span)) -> Result<Reply, End> {
    const API: &str = "sake::Vacate";
    let hwnd = Hwnd(handle.0);
    let thread = ctx.thread();
    let (old, old_ex, client) = full_window(ctx, hwnd, API)?;
    let (new, new_ex) = (style.0, ex_style.0);
    let rect = [x.0.cast_signed(), y.0.cast_signed(), width.0.cast_signed(), height.0.cast_signed()];
    let mut steps = announced(ctx, API)?;
    steps.extend(styled(hwnd, caption::GWL_STYLE, [old, new], Effect::Style { hwnd, value: new }));
    let topped = new_ex | WS_EX_TOPMOST;
    // 枠のある様式を戻すと拡張の様式に WS_EX_WINDOWEDGE が付く。
    let old_ex = if frame::captioned(new) { old_ex | WS_EX_WINDOWEDGE } else { old_ex };
    let told = |message, styles| sending(hwnd, message, Param::Value(caption::GWL_EXSTYLE), Param::Style(styles), Check::Nothing);
    steps.extend([told(WM_STYLECHANGING, [old_ex, new_ex]), Step::Effect(Effect::ExStyle { hwnd, value: topped }), told(WM_STYLECHANGED, [old_ex, topped])]);
    if frame::captioned(new) {
        create::post_rendering(ctx, thread, hwnd, true)?;
    }
    ctx.dll_mut().placing.insert(hwnd, crate::place::spanned(rect));
    steps.push(positioning(hwnd, HWND_NOTOPMOST, rect, SWP_NOACTIVATE));
    steps.push(placing(hwnd, HWND_NOTOPMOST, SWP_NOACTIVATE));
    steps.extend([Step::Effect(Effect::ExStyle { hwnd, value: new_ex }), painted(hwnd), moved(hwnd, HWND_NOTOPMOST, SWP_NOACTIVATE, client)]);
    steps.extend([Step::Effect(Effect::Unmoved(hwnd)), sending(hwnd, WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd, after: 0, flags: ORDER }, Check::Nothing), Step::Effect(Effect::Unplace(hwnd))]);
    steps.extend([painted(hwnd), erased(hwnd), Step::Effect(Effect::Arranged)]);
    ctx.dll_mut().marks.set_reframing(hwnd, Reframing::Left);
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// DispatchMessage の、全画面の切り替えの後の WM_DWMNCRENDERINGCHANGED: 手続きへ送る前に枠を作り直す (Windows 実機
/// guest/dxgiscreen.golden)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `End`
/// - 後: 枠を変える列を始め、終えたら同じ wParam の WM_DWMNCRENDERINGCHANGED を手続きへ送る @test(sake::guests dxgiscreen::the_default_host_matches_windows)
pub(crate) fn reframed(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, reframing: Reframing, wparam: u32, caller: Dispatcher) -> Result<Reply, End> {
    let thread = ctx.thread();
    let mut steps = super::fullscreen::reframe_steps(ctx, hwnd);
    if reframing == Reframing::Left {
        steps.extend([Step::Effect(Effect::Unmoved(hwnd)), sending(hwnd, WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd, after: 0, flags: ORDER }, Check::Nothing), Step::Effect(Effect::Unplace(hwnd))]);
        steps.extend([painted(hwnd), erased(hwnd)]);
    }
    seq::run(ctx, thread, steps, Done::RenderingLost { hwnd, wparam, caller })
}
