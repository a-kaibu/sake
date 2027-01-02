//! WM_WINDOWPOSCHANGED の既定の処理が送る WM_MOVE と WM_SIZE。

use sake::end::End;
use sake::win::Reply;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;

use super::wide::window_pos_flags;
use crate::api::{WM_MOVE, WM_SIZE};
use crate::input::point_lparam;
use crate::seq::{self, Done, SWP_NOCLIENTMOVE, SWP_NOCLIENTSIZE, Send, Step, Words};
use super::{Copied, SIZE_MAXIMIZED, SIZE_MINIMIZED, SIZE_RESTORED};
use crate::{Point, Rect, User};
use sake::win::state;

/// WM_WINDOWPOSCHANGED の既定の処理。
///
/// クライアントの大きさが変われば WM_SIZE を送る (Windows 実機 guest/sdlwindow.golden)。位置と大きさが共に
/// 変われば WM_MOVE (クライアントの左上の画面の座標。子は親のクライアントの座標) と WM_SIZE を送る (guest/setmenu.golden のメニューを
/// 付け外しした SetMenu)。位置だけなら WM_MOVE だけ (guest/swpmenu.golden・flatsb.golden)。
/// 最小化したウィンドウの WM_SIZE は SIZE_MINIMIZED (guest/minimize.golden)、最大化したウィンドウは SIZE_MAXIMIZED (guest/showmax.golden)。
///
/// # 契約
/// - 拒む: 送る列を始められなければ `End`
/// - 後: 上のメッセージを送って 0。WINDOWPOS を読めなければ access violation を上げる @test(sake::guests sdlwindow::the_default_host_matches_windows) @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests swpmenu::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, Option<&Copied>, Rect) -> Result<Reply, End>)]
pub(super) fn window_pos_changed(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, lparam: u32, copied: Option<&Copied>, client_rect: Rect) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let flags = match window_pos_flags(ctx, lparam, copied)? {
        Ok(flags) => flags,
        Err(raise) => return Ok(raise),
    };
    let steps = position_steps(ctx.dll(), handle, flags, client_rect)?;
    if steps.is_empty() {
        return Ok(Reply::Return(0));
    }
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// WM_WINDOWPOSCHANGED の旗 `flags` の既定の処理が送る WM_MOVE と WM_SIZE の段。
///
/// # 契約
/// - 拒む: ウィンドウか子の親が無ければ内部の不変条件の違反
/// - 後: クライアントが動けば WM_MOVE、大きさが変われば WM_SIZE @test(sake::guests listgrow::the_default_host_matches_windows)
pub(crate) fn position_steps(user: &User, handle: Hwnd, flags: u32, client_rect: Rect) -> Result<Vec<Step>, End> {
    let sake_geom::Size { width, height } = client_rect.size();
    let zoomed = user.window(handle.0).is_some_and(|window| window.style & crate::frame::WS_MAXIMIZE != 0);
    let kind = if user.iconics.minimized(handle) {
        SIZE_MINIMIZED
    } else if zoomed {
        SIZE_MAXIMIZED
    } else {
        SIZE_RESTORED
    };
    let size = Send::values(handle, Words { message: WM_SIZE, wparam: kind, lparam: point_lparam(Point { x: width.cast_signed(), y: height.cast_signed() }) });
    let family = user.window(handle.0).ok_or(state("位置の変わったウィンドウが無い"))?.family;
    let corner = crate::family::relative(user, family, client_rect).ok_or(state("子の親が無い"))?;
    let origin = Send::values(handle, Words { message: WM_MOVE, wparam: 0, lparam: point_lparam(corner) });
    let steps = match (flags & SWP_NOCLIENTMOVE != 0, flags & SWP_NOCLIENTSIZE != 0) {
        (true, true) => Vec::new(),
        (true, false) => vec![Step::Send(size)],
        (false, false) => vec![Step::Send(origin), Step::Send(size)],
        (false, true) => vec![Step::Send(origin)],
    };
    Ok(steps)
}
