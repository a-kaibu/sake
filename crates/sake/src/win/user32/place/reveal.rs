//! 題名の欄のある重なるウィンドウを、活性にせずに、置き直して見せる SetWindowPos (HWND_NOTOPMOST と SWP_NOACTIVATE |
//! SWP_SHOWWINDOW | SWP_NOCOPYBITS。Unity 5.6 のプレイヤーがウィンドウを見せる体験版 35b2)。
//!
//! Windows 実機 (guest/unitywin.golden) の決まり: 初めに最後のエラーを 0 にして WM_WINDOWPOSCHANGING (渡した値) を送る。
//! - 隠れていれば、WM_NCCALCSIZE (wParam 1)・WM_NCPAINT (1)・WM_ERASEBKGND・WM_WINDOWPOSCHANGED (既定の処理が WM_MOVE と WM_SIZE を
//!   送る)。Z 順の WM_WINDOWPOSCHANGING も活性化も無い。
//! - 見えていて長方形が今と同じなら、他には何も送らない。

use super::super::frame::{min_max, track, window_insets};
use super::super::input::WM_WINDOWPOSCHANGED;
use super::super::input::api::OTHER_APP_WINDOW;
use super::super::seq::{self, Check, Done, Effect, Param, SWP_NOCLIENTMOVE, SWP_NOCLIENTSIZE, Step};
use super::super::{Hwnd, Rect, User};
use super::moving::move_window_case;
use super::{SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_SHOWWINDOW, WM_ERASEBKGND, WM_NCCALCSIZE, WM_NCPAINT, changing, sending, spanned};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

/// 渡す旗。
pub(super) const REVEAL_FLAGS: u32 = SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOCOPYBITS;
/// 見えるようになった WM_WINDOWPOSCHANGED の旗に付く印 (Windows 実機)。
const BECAME_VISIBLE: u32 = 0x1000_0000;

/// 見せる形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Reveal {
    /// もう見えて、長方形も同じ。
    Same,
    /// 隠れたウィンドウの左上と大きさの両方を変えて見せる。
    Shown,
}

/// 長方形が `from` のウィンドウ (`visible` は見えるか) を `to` に見せる形。
///
/// # 契約
/// - 拒む: 見えるウィンドウの長方形を変えるか、隠れたウィンドウの左上か大きさのどちらかを変えずに見せるなら、測っていないのでその場合 @kani(user_reveal_shape)
/// - 後: 上の形 @kani(user_reveal_shape)
///
/// 篩型で絞らない: 長方形はどの値でも (比べるだけ)
#[flux_rs::spec(fn(bool, Rect, Rect) -> Result<Reveal, User32Case>)]
pub(in crate::win::user32) const fn reveal_shape(visible: bool, from: Rect, to: Rect) -> Result<Reveal, User32Case> {
    let moved = from.left != to.left || from.top != to.top;
    let sized = from.right.wrapping_sub(from.left) != to.right.wrapping_sub(to.left) || from.bottom.wrapping_sub(from.top) != to.bottom.wrapping_sub(to.top);
    match (visible, moved, sized) {
        (true, false, false) => Ok(Reveal::Same),
        (false, true, true) => Ok(Reveal::Shown),
        (true, _, _) => Err(User32Case::RevealMovesVisible),
        (false, _, _) => Err(User32Case::RevealInPlace),
    }
}

/// SetWindowPos(`handle`, HWND_NOTOPMOST, `rect` (左、上、幅、高さ), [`REVEAL_FLAGS`])。
///
/// # 契約
/// - 前: `handle` は呼んだスレッドのウィンドウ @caller
/// - 拒む: 題名の欄の無いか、ポップアップか子かメニューのあるウィンドウ、[`reveal_shape`] の拒む形、WM_GETMINMAXINFO の既定の範囲が大きさを変える形なら `End`
/// - 後: 移す先を覚えて、このモジュールの頭の順の列を始めて TRUE。最後のエラーは 0 @test(sake::guests unitywin::the_default_host_matches_windows) @test(sake::guests unityswap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4]) -> Result<Reply, End>)]
pub(super) fn reveal(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, rect: [i32; 4]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let thread = ctx.at().thread;
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    move_window_case(window.style).map_err(|case| unsupported(API, case))?;
    if window.menu.is_some() {
        return Err(unsupported(API, User32Case::MoveOtherStyle));
    }
    let target = spanned(rect);
    let shape = reveal_shape(window.visible, window.window, target).map_err(|case| unsupported(API, case))?;
    if track(target, &min_max(ctx.dll().desktop.screen, window_insets(API, crate::win::user32::frame::era(API, ctx.core())?, window)?)) != Some(target) {
        return Err(unsupported(API, User32Case::MoveTracked));
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    ctx.dll_mut().placing.insert(handle, target);
    let requested = changing(handle, rect, REVEAL_FLAGS);
    if shape == Reveal::Same {
        return seq::run(ctx, thread, vec![requested, Step::Effect(Effect::Unplace(handle))], Done::Value(TRUE));
    }
    let steps = vec![
        requested,
        sending(handle, WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: OTHER_APP_WINDOW, flags: REVEAL_FLAGS | SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE }, Check::CalcSize(handle)),
        Step::Effect(Effect::Show(handle)),
        sending(handle, WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
        sending(handle, WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        sending(handle, WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: REVEAL_FLAGS | BECAME_VISIBLE }, Check::Nothing),
        Step::Effect(Effect::Arranged),
    ];
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}
