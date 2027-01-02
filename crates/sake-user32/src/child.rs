//! ゲストのクラスの子のウィンドウ (WS_CHILD): CreateWindowExA と CreateWindowExW の続き ([`make`])、表示と非表示の段 ([`showing`])、並べ替え・破棄の、子だけの規則。
//!
//! Windows 実機 (808) で測った順:
//!
//! - 作成 (guest/childwin.golden): 子へ WM_NCCREATE・WM_NCCALCSIZE・WM_CREATE・WM_SIZE・WM_MOVE (親のクライアントの左上からの位置)、親へ
//!   WM_PARENTNOTIFY (下の語は WM_CREATE、上の語は番号の下の 16 ビット、lParam は子)、WS_VISIBLE なら子へ WM_SHOWWINDOW (1)。最後の
//!   エラーは変えない。WM_NCCREATE が 0 を返せば WM_NCDESTROY だけを送って 0。WM_CREATE が -1 を返せば自分で壊すときと同じ順で壊して 0。
//! - 破棄 (guest/childwin.golden・childdlg.golden): WM_UAHDESTROYWINDOW、親へ WM_PARENTNOTIFY (下の語は WM_DESTROY)、WS_VISIBLE なら
//!   WM_SHOWWINDOW (0)、WM_DESTROY、WM_NCDESTROY。最後のエラーは変えない。親と一緒に壊すときは WM_DESTROY と WM_NCDESTROY だけ。
//! - 見えない親の中の ShowWindow(SW_SHOW) (guest/childdlg.golden): WM_SHOWWINDOW (1) だけを送って 0。二度目は何も送らずに 0x18。
//! - 見えない親の中の ShowWindow(SW_HIDE) (guest/childmove.golden・dlgchild.golden): WM_SHOWWINDOW (0) だけを送って 0x18。
//! - 見える親の中の表示と、見える子を隠すか壊すとき (guest/childseen.golden・childshow.golden): WM_SHOWWINDOW の後に、
//!   WM_WINDOWPOSCHANGING・描き直し ([`super::exposure`])・WM_WINDOWPOSCHANGED を送る。
//! - 並べ替え (guest/ownedtool.golden): WM_WINDOWPOSCHANGING と、並びが変わるときだけ WM_WINDOWPOSCHANGED。

pub(super) use sake_user32_core::childframe::insets;
use sake_user32_core::child::{Asked, Notice, notification};
use sake_geom::{Point, Size};
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake_user32_core::bar::{Inks, child_fills};
use super::syscolor::{Color, rgb};
use crate::seq::Words;
use sake::end::End;
use sake::win::api::unsupported;
use crate::then::UserThen;
use sake::win::callback::Arg;
use crate::create::CreateStep;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::{Reply, state};
use super::api::{WM_NCCREATE, send};
use super::defproc::WM_ERASEBKGND;
use super::create::create_struct;
use super::seq::{self, Check, Effect, Param, Send, Step, WindowPos};
use super::{Family, Hwnd, Rect, Role, Window};

/// WM_PARENTNOTIFY。
pub(super) use sake_user32_core::wm::WM_PARENTNOTIFY;
/// WM_SHOWWINDOW。
use sake_user32_core::wm::WM_SHOWWINDOW;
/// WM_NCPAINT。
use sake_user32_core::wm::WM_NCPAINT;
/// WS_VSCROLL。
pub(super) const WS_VSCROLL: u32 = 0x0020_0000;
/// WS_HSCROLL。
pub(super) const WS_HSCROLL: u32 = 0x0010_0000;
/// 見せる WM_WINDOWPOSCHANGING の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW)。
const REVEAL_FLAGS: u32 = 0x0057;
/// 隠す WM_WINDOWPOSCHANGING の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW)。
const CONCEAL_FLAGS: u32 = 0x0097;
/// 位置も大きさも変わらない WM_WINDOWPOSCHANGED に足される旗。
const PLACED_FLAGS: u32 = seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;

/// 親への WM_PARENTNOTIFY の wParam ([`notification`])。
#[must_use]
pub(super) const fn notify(message: u32, id: u32) -> u32 {
    notification(Notice { message, id })
}

/// 親のクライアントの左上 `origin` からの位置と大きさ `[x, y, cx, cy]` の、画面の座標の長方形。
///
/// # 契約
/// - 拒む: [`sake_user32_core::child::placed`] の拒む値なら `ChildPlacement`
/// - 後: [`sake_user32_core::child::placed`] の長方形 @test(sake::guests childwin::the_default_host_matches_windows)
pub(super) fn placed((left, top): (i32, i32), [x, y, cx, cy]: [u32; 4]) -> Result<Rect, User32Case> {
    sake_user32_core::child::placed(Point { x: left, y: top }, Asked { x, y, cx, cy }).ok_or(User32Case::ChildPlacement)
}

/// 親への WM_PARENTNOTIFY の段。親が子のウィンドウでも、その上の先祖へは知らせない (guest/nestchild.golden)。
///
/// # 契約
/// - 拒む: 知らせを受ける親が無ければ `None` ([`told`])
/// - 後: 子 `child` の親に、`child` の `event` を [`notify`] の wParam で知らせる段 @test(sake::guests childwin::the_default_host_matches_windows) @test(sake::guests childstyle::the_default_host_matches_windows)
fn tell_parent(user: &User, child: Hwnd, event: u32, id: u32) -> Option<Step> {
    let parent = user.windows.get(&child).and_then(|window| sake_user32_core::child::parent::told(window.family, window.ex_style))?;
    Some(Step::Send(Send::values(parent, Words { message: WM_PARENTNOTIFY, wparam: notify(event, id), lparam: child.0 })))
}

/// ウィンドウ `hwnd` が WS_CLIPCHILDREN か。
///
/// # 契約
/// - 後: 無いウィンドウは偽。他は様式に WS_CLIPCHILDREN があれば真 @test(sake::guests sfxpress::the_default_host_matches_windows)
#[must_use]
pub(super) fn clips_children(user: &User, hwnd: Hwnd) -> bool {
    user.window(hwnd.0).is_some_and(|window| window.style & super::frame::WS_CLIPCHILDREN != 0)
}

/// 枠を描き直す範囲が `region` の WM_NCPAINT の段 (全体は 1)。
///
/// # 契約
/// - 後: `hwnd` へ、結果を使わない WM_NCPAINT を送る段 @test(sake::guests childshow::the_default_host_matches_windows)
pub(super) const fn frame_step(hwnd: Hwnd, region: Param) -> Step {
    Step::Send(Send { hwnd, message: WM_NCPAINT, wparam: region, lparam: Param::Value(0), check: Check::Nothing })
}

/// 後ろの窓が 0 の WINDOWPOS のメッセージの段。
///
/// # 契約
/// - 後: `hwnd` へ、位置と大きさ `rect`・旗 `flags` の WINDOWPOS を指す `message` を送る段 @test(sake::guests mcivideo::the_default_host_matches_windows)
const fn placing(hwnd: Hwnd, message: u32, rect: [i32; 4], flags: u32) -> Step {
    Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam: Param::Pos(WindowPos { hwnd, after: 0, rect, flags }), check: Check::Nothing })
}

/// 更新の領域だけへ描く DC の WM_ERASEBKGND の段。
///
/// # 契約
/// - 後: `hwnd` へ WM_ERASEBKGND を送り、消去の求めを済ませる段 @test(sake::guests mcivideo::the_default_host_matches_windows)
pub(crate) const fn erase(hwnd: Hwnd) -> Step {
    Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) })
}

/// `hwnd` 自身に、そのスレッドのフォーカスがあるか。
///
/// # 契約
/// - 後: ウィンドウのスレッドの待ち行列のフォーカスが `hwnd` なら真 @test(sake::guests childnest::the_default_host_matches_windows)
#[must_use]
pub(super) fn focused(user: &User, hwnd: Hwnd) -> bool {
    user.window(hwnd.0).and_then(|window| user.queues.get(&window.thread)).is_some_and(|queue| queue.focus.hwnd() == Some(hwnd))
}

pub mod arrange;
mod conceal;
mod make;
pub(super) use make::{create, create_of, created, refused};
mod showing;
pub(super) use showing::{Spot, hide, leave_steps, reveal_steps, show, show_steps, spot};
pub(crate) use sake_user32_core::child::showing::Drawing;
pub(crate) use conceal::conceal_steps;
pub(crate) mod nonclient;
pub(super) mod shift;

/// WM_PAINT の始めに、見せてから枠を描いていないウィンドウ `hwnd` へ送る WM_NCPAINT の段。描いたことにする。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反と、[`super::exposure::frame_region`] の拒むもの
/// - 後: 枠を描いていなければ更新の領域の段、他は無い @test(sake::guests sheetshow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描いたことにした後で領域を作れずに止まる
pub(crate) fn unframed_step(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Option<Step>, End> {
    let paint = ctx.dll_mut().paints.get_mut(hwnd).ok_or(sake::win::state("描くウィンドウが無い"))?;
    if !paint.border.painted() {
        return Ok(None);
    }
    let update = paint.update.clone();
    let region = super::exposure::frame_region(ctx, hwnd, &update)?;
    Ok(Some(frame_step(hwnd, region)))
}
