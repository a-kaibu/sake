//! 見えるウィンドウを、中の寸法が決めた大きさになるように置く (IDXGISwapChain::ResizeTarget の列)。
//!
//! Windows 実機の順 (guest/d3d11swap.golden): 中の寸法を枠の幅だけ広げた長方形を、SWP_NOMOVE | SWP_NOZORDER の
//! SetWindowPos と同じ列で送る。WM_WINDOWPOSCHANGING (既定の処理が WM_GETMINMAXINFO を送る) を送り、大きさが変わらなければ
//! それで終え、最後のエラーも変えない。縮めるときは WM_NCCALCSIZE・WM_NCPAINT・WM_ERASEBKGND・WM_WINDOWPOSCHANGED (既定の
//! 処理が WM_SIZE を送る) を送り、更新の領域は足さず、最後のエラーは送り終えてから 0。CS_VREDRAW と CS_HREDRAW のあるクラスなら、
//! 縮めても伸ばしても同じ列を送り、クライアントの全体が更新の領域になる (guest/unityswap.golden)。

use sake_user32_core::offscreen::resized;
use super::visible::CS_REDRAW;
use super::{HWND_TOP, Presence, SWP_NOMOVE, SWP_NOZORDER, WM_ERASEBKGND, WM_NCCALCSIZE, WM_NCPAINT, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use sake::end::End;
use sake::win::{Reply, state};
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use crate::frame::{min_max, track, window_insets};
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::{Hwnd, Rect, User};

/// SetWindowPos の旗 (SWP_NOMOVE | SWP_NOZORDER)。
const RESIZE: u32 = SWP_NOMOVE | SWP_NOZORDER;

/// 置く前と後の大きさの関係。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(crate) enum Fit {
    /// 変わらない。
    Same,
    /// どちらの辺も伸びない。描いた画素は残る。
    Shrunk,
    /// クライアントの全体を描き直す。
    Whole,
}

/// 幅と高さが `old` の、クラスの様式が `class` のウィンドウを `new` にする形。
///
/// # 契約
/// - 拒む: 大きさが変わるときに、CS_VREDRAW と CS_HREDRAW の片方だけのクラスなら [`User32Case::FitOtherStyle`]、どちらも無いクラスでどちらかの辺が伸びれば [`User32Case::FitGrown`] (測っていない) @kani(user_fit_size)
/// - 後: 同じなら `Same`、CS_VREDRAW と CS_HREDRAW のクラスなら `Whole`、他は `Shrunk` @kani(user_fit_size)
pub(crate) const fn fit(class: u32, old: sake_geom::Size<u32>, new: sake_geom::Size<u32>) -> Result<Fit, User32Case> {
    if new.width == old.width && new.height == old.height {
        return Ok(Fit::Same);
    }
    match sake_user32_core::masks::Mask(CS_REDRAW).kept(class) {
        CS_REDRAW => Ok(Fit::Whole),
        0 if new.width > old.width || new.height > old.height => Err(User32Case::FitGrown),
        0 => Ok(Fit::Shrunk),
        _ => Err(User32Case::FitOtherStyle),
    }
}

/// ウィンドウ `hwnd` を、クライアントの幅と高さが `size` になるように置く。
///
/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでない、隠れた、題名の欄の無いか親のあるかポップアップかメニューのある、大きさの範囲で変わる、[`fit`] の拒む、大きさを変えるのに活性でないか中が 0 になる形なら `End`
/// - 後: 移す先を覚えて上の列を始め、S_OK。大きさが同じなら WM_WINDOWPOSCHANGING の後に移す先を忘れる @test(sake::guests d3d11swap::the_default_host_matches_windows) @test(sake::guests unityswap::the_default_host_matches_windows)
/// - 順序: 移す先を覚えてから列を始める
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, [u32; _]) -> Result<Reply, End>)]
pub fn fit_client(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, size: [u32; 2]) -> Result<Reply, End> {
    let at = ctx.at();
    let window = ctx.dll().window(hwnd.0).ok_or(unsupported(api, User32Case::MissingWindow))?;
    if window.thread != at.thread {
        return Err(unsupported(api, User32Case::OtherThreadsWindow));
    }
    if !window.visible() {
        return Err(unsupported(api, User32Case::PosMoveHidden));
    }
    if !plainly_captioned(window, ctx.dll().bars.has(hwnd)) {
        return Err(unsupported(api, User32Case::FitOtherStyle));
    }
    let [width, height] = size.map(u32::cast_signed);
    let insets = window_insets(api, super::super::frame::era(api, ctx.core())?, window, ctx.dll().roles.of(hwnd))?;
    let asked = insets.window(Rect { left: 0, top: 0, right: width, bottom: height });
    let sake_geom::Size { width: cx, height: cy } = asked.size();
    let (cx, cy) = (cx.cast_signed(), cy.cast_signed());
    let old = window.window;
    let target = resized(old, sake_geom::Size { width: cx, height: cy });
    let tracked = track(target, &min_max(ctx.dll().desktop.screen(), insets)).ok_or(unsupported(api, User32Case::MoveTracked))?;
    let class = ctx.dll().local.classes.get(&window.atom).ok_or(state("ウィンドウのクラスが無い"))?.style;
    let shape = fit(class, old.size(), tracked.size()).map_err(|case| unsupported(api, case))?;
    let active = if ctx.dll().desktop.activation.active() == Some(hwnd) { Presence::Active } else { Presence::Inactive };
    if shape != Fit::Same && (active != Presence::Active || size.contains(&0)) {
        return Err(unsupported(api, User32Case::FitInactiveOrEmpty));
    }
    ctx.dll_mut().placing.insert(hwnd, target);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd, message, wparam, lparam, check });
    let requested = WindowPos { hwnd, after: HWND_TOP, rect: [asked.left, asked.top, cx, cy], flags: RESIZE };
    let changing = send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(requested), Check::Nothing);
    if shape == Fit::Same {
        return seq::run(ctx, at.thread, vec![changing, Step::Effect(Effect::Unplace(hwnd))], Done::Value(S_OK));
    }
    let mut steps = vec![
        changing,
        send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd, after: HWND_TOP, flags: RESIZE | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE }, Check::CalcSize(hwnd)),
    ];
    if shape == Fit::Whole {
        steps.push(Step::Effect(Effect::Invalidate(hwnd)));
    }
    steps.extend([
        send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
        send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(hwnd)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd, after: HWND_TOP, flags: RESIZE | seq::SWP_NOCLIENTMOVE }, Check::Nothing),
        Step::Succeed,
    ]);
    seq::run(ctx, at.thread, steps, Done::Value(S_OK))
}

/// 題名の欄があり、親もメニューの行も無い、重なるウィンドウか。
///
/// # 契約
/// - 後: 様式に WS_CAPTION の両方のビットがあって WS_POPUP と WS_CHILD が無く、メニューも無ければ真 @test(sake::guests unitywin::the_default_host_matches_windows)
pub(crate) const fn plainly_captioned(window: &sake_user32_core::window::Window, menu: bool) -> bool {
    crate::frame::captioned(window.style) && window.style & (crate::frame::WS_POPUP | crate::family::WS_CHILD) == 0 && !menu
}
