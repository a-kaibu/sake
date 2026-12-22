//! 見えるウィンドウを、中の寸法が決めた大きさになるように置く (IDXGISwapChain::ResizeTarget の列)。
//!
//! Windows 実機の順 (guest/d3d11swap.golden): 中の寸法を枠の幅だけ広げた長方形を、SWP_NOMOVE | SWP_NOZORDER の
//! SetWindowPos と同じ列で送る。WM_WINDOWPOSCHANGING (既定の処理が WM_GETMINMAXINFO を送る) を送り、大きさが変わらなければ
//! それで終え、最後のエラーも変えない。縮めるときは WM_NCCALCSIZE・WM_NCPAINT・WM_ERASEBKGND・WM_WINDOWPOSCHANGED (既定の
//! 処理が WM_SIZE を送る) を送り、更新の領域は足さず、最後のエラーは送り終えてから 0。

use super::{HWND_TOP, Presence, SWP_NOMOVE, SWP_NOZORDER, WM_ERASEBKGND, WM_NCCALCSIZE, WM_NCPAINT, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::ole32::com::S_OK;
use crate::win::user32::frame::{WS_CAPTION, WS_POPUP, min_max, track, window_insets};
use crate::win::user32::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::win::user32::{Hwnd, Rect, User};

/// SetWindowPos の旗 (SWP_NOMOVE | SWP_NOZORDER)。
const RESIZE: u32 = SWP_NOMOVE | SWP_NOZORDER;

/// 置く前と後の大きさの関係。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(in crate::win::user32) enum Fit {
    /// 変わらない。
    Same,
    /// どちらの辺も伸びない。
    Shrunk,
}

/// 幅と高さが `old` のウィンドウを `new` にする形。
///
/// # 契約
/// - 拒む: どちらかの辺が伸びれば `None` (測っていない)
/// - 後: 同じなら `Same`、他は `Shrunk` @kani(user_fit_size)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn((u32, u32), (u32, u32)) -> Option<Fit>)]
pub(in crate::win::user32) const fn fit(old: (u32, u32), new: (u32, u32)) -> Option<Fit> {
    if new.0 > old.0 || new.1 > old.1 {
        None
    } else if new.0 == old.0 && new.1 == old.1 {
        Some(Fit::Same)
    } else {
        Some(Fit::Shrunk)
    }
}

/// ウィンドウ `hwnd` を、クライアントの幅と高さが `size` になるように置く。
///
/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでない、隠れた、題名の欄の無いか親のあるかポップアップかメニューのある、大きさの範囲で変わる、伸びる、縮めるのに活性でないか中が 0 になる形なら `End`
/// - 後: 移す先を覚えて上の列を始め、S_OK。大きさが同じなら WM_WINDOWPOSCHANGING の後に移す先を忘れる @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 寸法はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, [u32; _]) -> Result<Reply, End>)]
pub(in crate::win) fn fit_client(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, size: [u32; 2]) -> Result<Reply, End> {
    let at = ctx.at();
    let window = ctx.dll().window(hwnd.0).ok_or(unsupported(api, User32Case::MissingWindow))?;
    if window.thread != at.thread {
        return Err(unsupported(api, User32Case::OtherThreadsWindow));
    }
    if !window.visible {
        return Err(unsupported(api, User32Case::PosMoveHidden));
    }
    if window.style & WS_CAPTION != WS_CAPTION || window.style & (WS_POPUP | super::WS_CHILD) != 0 || window.menu.is_some() {
        return Err(unsupported(api, User32Case::FitOtherStyle));
    }
    let [width, height] = size.map(u32::cast_signed);
    let insets = window_insets(api, super::super::frame::era(api, ctx.core())?, window)?;
    let asked = insets.window(Rect { left: 0, top: 0, right: width, bottom: height });
    let (cx, cy) = asked.size();
    let (cx, cy) = (cx.cast_signed(), cy.cast_signed());
    let old = window.window;
    let target = Rect { left: old.left, top: old.top, right: old.left.wrapping_add(cx), bottom: old.top.wrapping_add(cy) };
    let tracked = track(target, &min_max(ctx.dll().desktop.screen, insets)).ok_or(unsupported(api, User32Case::MoveTracked))?;
    let shape = fit(old.size(), tracked.size()).ok_or(unsupported(api, User32Case::FitGrown))?;
    let active = if ctx.dll().desktop.activation.active() == Some(hwnd) { Presence::Active } else { Presence::Inactive };
    if shape == Fit::Shrunk && (active != Presence::Active || size.contains(&0)) {
        return Err(unsupported(api, User32Case::FitInactiveOrEmpty));
    }
    ctx.dll_mut().placing.insert(hwnd, target);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd, message, wparam, lparam, check });
    let requested = WindowPos { hwnd, after: HWND_TOP, rect: [asked.left, asked.top, cx, cy], flags: RESIZE };
    let changing = send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(requested), Check::Nothing);
    let steps = match shape {
        Fit::Same => vec![changing, Step::Effect(Effect::Unplace(hwnd))],
        Fit::Shrunk => vec![
            changing,
            send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd, after: HWND_TOP, flags: RESIZE | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE }, Check::CalcSize(hwnd)),
            send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
            send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(hwnd)),
            send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd, after: HWND_TOP, flags: RESIZE | seq::SWP_NOCLIENTMOVE }, Check::Nothing),
            Step::Succeed,
        ],
    };
    seq::run(ctx, at.thread, steps, Done::Value(S_OK))
}
