//! 全画面の装置 (Direct3D) が user32 の中で行うことの入口。user32 の export しない入口 ([`sake::win::leaf::Leaf`] の entries) なので、ゲストの
//! GetProcAddress では引けず、Windows の export の表にも載らない。
//!
//! Windows 実機 (guest/d3d8full.golden) の順: 画面の大きさを替えて WM_DISPLAYCHANGE を配り、窓の様式から枠とボタンと
//! WS_POPUP を除き (WM_STYLECHANGING・WM_STYLECHANGED)、拡張の様式の書き換えを知らせてから最前面にする。窓の長方形は画面の全体に
//! なるが、クライアントは前の枠の幅のまま、投函したメッセージを取り出してから新しい様式の枠になる。戻すときは様式を戻してから画面の大きさを
//! 戻し、窓の長方形は全画面のまま残り、最前面も残る。

use sake_user32_core::control::calc::Bit;
use sake_user32_core::mapping::{Spread, point_word, spread_client};
use sake::end::End;
use sake::run::Screen;
use sake::win::Reply;
use sake::win::api::{Api, unsupported};
use sake::win::args::{Hwnd as Window32, Span};
use sake::win::ctx::Ctx;
use sake::win::state;

use crate::cases::User32Case;
use crate::input::WM_WINDOWPOSCHANGED;
use crate::input::WM_WINDOWPOSCHANGING;
use crate::seq::WindowPos;
use sake::win::WinError;
use crate::place::{WM_ERASEBKGND, WM_NCCALCSIZE, WM_NCPAINT, positioning, sending};
use crate::defproc::{WM_STYLECHANGED, WM_STYLECHANGING};
use crate::desktop::desktop_rect;
use crate::family::listed;
use crate::frame::{self, WS_EX_TOPMOST};
use crate::seq::{self, Check, Done, Effect, Param, Send, Step};
use crate::{Hwnd, User, caption, create};

use super::BITS;
use super::occupy::{occupy, vacate};
use super::switch::WM_DISPLAYCHANGE;

/// 全画面の装置の入口。
pub static ENTRIES: [Api; 9] = [
    row!(User32, "sake::Spread", spread_window),
    row!(User32, "sake::Topmost", topmost),
    row!(User32, "sake::ScreenMode", screen_mode),
    row!(User32, "sake::ScreenSwitch", screen_switch),
    row!(User32, "sake::ScreenAnnounce", screen_announce),
    row!(User32, "sake::Cover", cover),
    row!(User32, "sake::Uncover", uncover),
    row!(User32, "sake::Occupy", occupy),
    row!(User32, "sake::Vacate", vacate),
];

/// 全画面の装置の窓の枠を作り直すときの SetWindowPos の旗 (Windows 実機の値)。
const FRAMED: u32 = 0x0037;
/// その WM_NCCALCSIZE と WM_WINDOWPOSCHANGED の旗 (Windows 実機の値)。
const CARRIED: u32 = 0x1837;

/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE。
const ORDERED: u32 = 0x13;
/// その WM_WINDOWPOSCHANGED の旗に足す旗 (SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE)。
const PLACED: u32 = 0x1800;

/// 全画面にすると除く様式: WS_POPUP と、題名の欄・枠・システムメニュー・最小化と最大化のボタン。
pub(crate) const REMOVED: u32 = frame::WS_POPUP | frame::WS_CAPTION | frame::WS_THICKFRAME | frame::WS_SYSMENU | frame::WS_MINIMIZEBOX | frame::WS_MAXIMIZEBOX;

/// 全画面にすると測った窓の様式の全て (除くもの、見える、重なりの切り取り)。
const MEASURED: u32 = REMOVED | frame::WS_VISIBLE | frame::WS_CLIPSIBLINGS;

/// 画面の大きさを `width`x`height` にして、呼んだスレッドの親の無いウィンドウの全てに WM_DISPLAYCHANGE を送る (同じ大きさでも送る)。
///
/// # 契約
/// - 拒む: 測っていない画面の大きさ、他のスレッドの親の無いウィンドウがあれば `End`
/// - 後: 最後のエラーを 0 にして送り、0 @test(sake::guests d3d8full::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Span, Span)) -> Result<Reply, End>)]
fn screen_mode(ctx: &mut Ctx<'_, '_, User>, (width, height): (Span, Span)) -> Result<Reply, End> {
    screen_switch(ctx, (width, height))?;
    ctx.set_last_error(WinError::SUCCESS)?;
    screen_announce(ctx, (width, height, Span(BITS)))
}

/// 画面の大きさを `width`x`height` にする (何も送らない)。DirectDraw は窓を覆ってから知らせる (guest/ddwindow.golden)。
///
/// # 契約
/// - 拒む: 測っていない画面の大きさ、他のスレッドの親の無いウィンドウがあれば `End`
/// - 後: 画面の大きさを替えて 0 @test(sake::guests ddwindow::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Span, Span)) -> Result<Reply, End>)]
fn screen_switch(ctx: &mut Ctx<'_, '_, User>, (width, height): (Span, Span)) -> Result<Reply, End> {
    const API: &str = "sake::ScreenSwitch";
    let screen = Screen::sized(sake_geom::Size { width: width.0, height: height.0 }).ok_or(unsupported(API, User32Case::UnmeasuredDisplaySize))?;
    tops(ctx, API)?;
    if screen != ctx.dll().desktop.screen() {
        let (user, surfaces, _) = crate::needs::surfaces(ctx);
        user.desktop.switch(surfaces, screen);
    }
    Ok(Reply::Return(0))
}

/// 呼んだスレッドの親の無いウィンドウの全てに、幅・高さ・深さの WM_DISPLAYCHANGE を送る。
///
/// # 契約
/// - 拒む: 他のスレッドの親の無いウィンドウがあれば `End`
/// - 後: 呼んだときの最後のエラーのまま送り、0 @test(sake::guests ddwindow::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Span, Span, Span)) -> Result<Reply, End>)]
fn screen_announce(ctx: &mut Ctx<'_, '_, User>, (width, height, bits): (Span, Span, Span)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let size = Param::Value(point_word(sake_geom::Point { x: width.0.cast_signed(), y: height.0.cast_signed() }));
    let told = tops(ctx, "sake::ScreenAnnounce")?.into_iter().map(|hwnd| Step::Send(Send { hwnd, message: WM_DISPLAYCHANGE, wparam: Param::Value(bits.0), lparam: size, check: Check::Nothing }));
    seq::run(ctx, thread, told.collect(), Done::Value(0))
}

/// DirectDraw の排他の協調レベルのウィンドウ `hwnd` を、左上 (0,0) の `width`x`height` にする (重なりと活性は替えない)。
///
/// # 契約
/// - 拒む: 呼んだスレッドのものでないか隠れたウィンドウなら `End`
/// - 後: 様式によらず、大きさを替える知らせの列を始める @test(sake::guests ddwindow::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Window32, Span, Span)) -> Result<Reply, End>)]
fn spread_window(ctx: &mut Ctx<'_, '_, User>, (handle, width, height): (Window32, Span, Span)) -> Result<Reply, End> {
    const API: &str = "sake::Spread";
    let thread = ctx.thread();
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if window.thread != thread || !window.visible() {
        return Err(unsupported(API, User32Case::FullScreenWindow));
    }
    crate::reshape::reshape(ctx, handle.0, [0, 0, width.0.cast_signed(), height.0.cast_signed()], crate::place::MOVE_FLAGS, false)
}

/// DirectDraw の排他の協調レベルのウィンドウ `hwnd` を最前面にする (`after` が HWND_TOPMOST) か、最前面をやめる (HWND_NOTOPMOST)。
///
/// Windows 実機 (guest/ddwindow.golden): 活性も位置も大きさも替えない SetWindowPos の知らせを、もう最前面でも送る。
///
/// # 契約
/// - 拒む: 呼んだスレッドのものでないウィンドウなら `End`
/// - 後: 最後のエラーを 0 にして知らせ、WS_EX_TOPMOST を替え、最前面にするなら一番前へ出して 0 @test(sake::guests ddwindow::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Window32, Span)) -> Result<Reply, End>)]
fn topmost(ctx: &mut Ctx<'_, '_, User>, (handle, after): (Window32, Span)) -> Result<Reply, End> {
    const API: &str = "sake::Topmost";
    let (hwnd, after) = (Hwnd(handle.0), after.0);
    let thread = ctx.thread();
    let window = ctx.dll().window(hwnd.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if window.thread != thread {
        return Err(unsupported(API, User32Case::FullScreenWindow));
    }
    let front = after == crate::place::HWND_TOPMOST;
    let value = sake_user32_core::restyle::stacked_ex_style(window.ex_style, front);
    let pos = WindowPos { hwnd, after, rect: [0; 4], flags: ORDERED };
    let mut steps = vec![Step::Succeed, sending(hwnd, WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(pos), Check::Nothing), Step::Effect(Effect::ExStyle { hwnd, value })];
    if front {
        steps.push(Step::Effect(Effect::Raise(hwnd)));
    }
    steps.push(sending(hwnd, WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd, after, flags: ORDERED | PLACED }, Check::Nothing));
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 親の無いウィンドウ。全てが呼んだスレッドのもののときだけ扱う。
pub(super) fn tops(ctx: &Ctx<'_, '_, User>, api: &'static str) -> Result<Vec<Hwnd>, End> {
    let thread = ctx.thread();
    let mut tops = Vec::new();
    for (hwnd, window) in &ctx.dll().windows {
        if listed(window.family) {
            tops.push(*hwnd);
        }
    }
    if tops.iter().any(|hwnd| ctx.dll().window(hwnd.0).is_some_and(|window| window.thread != thread)) {
        return Err(unsupported(api, User32Case::DisplayChangeOtherWindows));
    }
    Ok(tops)
}

/// 様式を書き換える知らせと書き換え。
pub(super) fn styled(hwnd: Hwnd, index: u32, [old, new]: [u32; 2], change: Effect) -> [Step; 3] {
    let send = |message| Step::Send(Send { hwnd, message, wparam: Param::Value(index), lparam: Param::Style([old, new]), check: Check::Nothing });
    [send(WM_STYLECHANGING), Step::Effect(change), send(WM_STYLECHANGED)]
}

/// ウィンドウ `hwnd` の長方形を画面の全体にする (クライアントは前の枠の幅のまま、描く所は画面の全体)。
fn spread(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(), End> {
    let screen = desktop_rect(ctx.dll().desktop.screen());
    let window = ctx.dll().window(hwnd.0).ok_or(state("全画面にするウィンドウが無い"))?;
    let (old, client) = (window.window, window.client());
    // 大きさが変われば枠を計算し直すので、除いた様式の窓の全体がクライアント。同じ大きさなら前の枠の幅が残る (guest/d3d8full.golden)。
    let inner = spread_client(Spread { window: old, client, screen }).ok_or(state("全画面の枠の幅"))?;
    let (user, surfaces, _) = crate::needs::surfaces(ctx);
    user.windows.place(surfaces, hwnd, screen, inner).ok_or(state("全画面にするウィンドウを置けない"))?;
    surfaces.place(hwnd, screen);
    Ok(())
}

/// 見えるウィンドウ `hwnd` を全画面の装置の窓にして、前の様式を返す。
///
/// # 契約
/// - 拒む: 呼んだスレッドのものでないか親のあるウィンドウ、隠れたウィンドウ、メニューのあるウィンドウ、測っていない様式なら `End`
/// - 後: 窓を画面の全体にし、様式から [`REMOVED`] を除いて最前面にする列を始め、前の様式を返す @test(sake::guests d3d8full::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Window32,)) -> Result<Reply, End>)]
fn cover(ctx: &mut Ctx<'_, '_, User>, (handle,): (Window32,)) -> Result<Reply, End> {
    const API: &str = "sake::Cover";
    let hwnd = Hwnd(handle.0);
    let thread = ctx.thread();
    let window = ctx.dll().window(hwnd.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let (old, ex_style) = (window.style, window.ex_style);
    if window.thread != thread || !listed(window.family) || !window.visible() || ctx.dll().bars.has(hwnd) || old & !MEASURED != 0 {
        return Err(unsupported(API, User32Case::FullScreenWindow));
    }
    spread(ctx, hwnd)?;
    let (new, kept) = stripped(ctx, hwnd, old, ex_style)?;
    let steps = styled(hwnd, caption::GWL_STYLE, [old, new], Effect::Style { hwnd, value: new })
        .into_iter()
        .chain(styled(hwnd, caption::GWL_EXSTYLE, [kept, kept], Effect::ExStyle { hwnd, value: kept | WS_EX_TOPMOST }))
        .chain([Step::Effect(Effect::Raise(hwnd))])
        .collect();
    seq::run(ctx, thread, steps, Done::Value(old))
}

/// 題名の欄と枠を除いた様式と、その拡張の様式。題名の欄があれば DWM の枠を描かない知らせを投函する。
///
/// # 契約
/// - 拒む: 投函できなければ `End`
/// - 後: 除いた様式と拡張の様式 @test(sake::guests d3d8full::the_default_host_matches_windows) @test(sake::guests dxgiscreen::the_default_host_matches_windows)
pub(super) fn stripped(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, old: u32, ex_style: u32) -> Result<(u32, u32), End> {
    let new = Bit { mask: REMOVED, on: false }.applied(old);
    let kept = sake_user32_core::restyle::edge_kept(sake_user32_core::template::Styles { style: new, ex_style });
    if frame::captioned(old) {
        create::post_rendering(ctx, ctx.thread(), hwnd, false)?;
    }
    Ok((new, kept))
}

/// 全画面の装置の窓 `hwnd` の様式を `style`、拡張の様式を `ex_style` (最前面は残す) に戻す。
///
/// # 契約
/// - 拒む: 呼んだスレッドのものでないウィンドウなら `End`
/// - 後: 様式の知らせの列を始め、題名の欄が戻るなら取り出すときに枠を作り直して、0 @test(sake::guests d3d8full::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Window32, Span, Span)) -> Result<Reply, End>)]
fn uncover(ctx: &mut Ctx<'_, '_, User>, (handle, style, ex_style): (Window32, Span, Span)) -> Result<Reply, End> {
    const API: &str = "sake::Uncover";
    let hwnd = Hwnd(handle.0);
    let thread = ctx.thread();
    let (value, ex_style) = (style.0, ex_style.0);
    let window = ctx.dll().window(hwnd.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if window.thread != thread {
        return Err(unsupported(API, User32Case::FullScreenWindow));
    }
    let old = window.style;
    let mut steps: Vec<Step> = styled(hwnd, caption::GWL_STYLE, [old, value], Effect::Style { hwnd, value }).into();
    steps.push(Step::Effect(Effect::ExStyle { hwnd, value: ex_style | WS_EX_TOPMOST }));
    if frame::captioned(value) {
        create::post_rendering(ctx, thread, hwnd, true)?;
        super::super::msg::queue(ctx.dll_mut(), thread)?.receive(vec![Step::Reframe(hwnd)]);
    }
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// [`Step::Reframe`] の中身: 全画面の装置が様式を替えた後で取り出すときに、窓の枠を作り直す段。
///
/// Windows 実機 (guest/d3d8full.golden): 枠を変える SetWindowPos (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE |
/// SWP_FRAMECHANGED) の列が届き、クライアントが様式の枠になる。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ空
/// - 後: 今の長方形を移す先にした枠を変える列 @test(sake::guests d3d8full::the_default_host_matches_windows)
pub(crate) fn reframe_steps(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Vec<Step> {
    let Some(rect) = ctx.dll().window(hwnd.0).map(|window| window.window) else { return Vec::new() };
    ctx.dll_mut().placing.insert(hwnd, rect);
    vec![
        positioning(hwnd, 0, [0; 4], FRAMED),
        sending(hwnd, WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd, after: 0, flags: CARRIED }, Check::CalcSize(hwnd)),
        sending(hwnd, WM_NCPAINT, Param::Repaint(hwnd), Param::Value(0), Check::Nothing),
        sending(hwnd, WM_ERASEBKGND, Param::UpdateDc, Param::Value(0), Check::Erase(hwnd)),
        sending(hwnd, WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd, after: 0, flags: CARRIED }, Check::Nothing),
    ]
}
