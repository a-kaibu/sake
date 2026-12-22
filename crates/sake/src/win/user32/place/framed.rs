//! 隠れた枠つきの重なるウィンドウを初めて置く SetWindowPos(SWP_NOZORDER | SWP_FRAMECHANGED) (体験版 9e38。guest/widewin.golden)。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::family::WS_CHILD;
use crate::win::user32::frame::{WS_CAPTION, WS_POPUP};
use crate::win::user32::input::{Focused, Place, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, activated_steps};
use crate::win::user32::seq::{self, Check, Done, Param, Send, Step, WindowPos};
use crate::win::user32::{Hwnd, User};

use super::{HWND_TOP, SWP_NOREDRAW, SWP_NOZORDER, WM_NCCALCSIZE, spanned};

/// 隠れたウィンドウを置いて枠を変える SetWindowPos の旗 (SWP_NOZORDER | SWP_FRAMECHANGED。Windows 実機 guest/widewin.golden)。
pub(super) const PLACE_FRAMED: u32 = SWP_NOZORDER | 0x0020;
/// 隠れたウィンドウを置いた WM_WINDOWPOSCHANGED の旗 (PLACE_FRAMED に SWP_NOREDRAW)。
const PLACED_FRAMED: u32 = PLACE_FRAMED | SWP_NOREDRAW;
/// 隠れたウィンドウを置く WM_NCCALCSIZE の WINDOWPOS の旗 (PLACED_FRAMED に SWP_NOCLIENTSIZE と SWP_NOCLIENTMOVE)。
const PLACE_FRAMED_CALC: u32 = PLACED_FRAMED | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;

/// SetWindowPos の SWP_NOZORDER | SWP_FRAMECHANGED で置けると測ったウィンドウか: 隠れた、題名の欄がありメニューの無い、
/// 親の無い重なるウィンドウを、クライアントの大きさが 0 の (`client_empty`) まま初めて置く形。
///
/// # 契約
/// - 拒む: 見える、題名の欄の無いか重なるウィンドウでないかメニューのある、クライアントの大きさが 0 でないなら、その場合 @kani(user_hidden_place_case)
/// - 後: 測った形なら `Ok(())`
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(bool, u32, bool, bool) -> Result<(), User32Case>)]
pub(in crate::win::user32) const fn hidden_place_case(visible: bool, style: u32, menu: bool, client_empty: bool) -> Result<(), User32Case> {
    if visible {
        return Err(User32Case::PosFrameVisible);
    }
    if style & WS_CAPTION != WS_CAPTION || style & (WS_POPUP | WS_CHILD) != 0 || menu {
        return Err(User32Case::PosFrameOtherStyle);
    }
    if !client_empty {
        return Err(User32Case::PosFrameSizedClient);
    }
    Ok(())
}

/// SetWindowPos(ウィンドウ, 後ろの窓は見ない, x, y, cx, cy, SWP_NOZORDER | SWP_FRAMECHANGED) で隠れたウィンドウを `rect` (左、上、
/// 幅、高さ) に置く。
///
/// Windows 実機 (guest/widewin.golden、他のアプリが前面): WM_WINDOWPOSCHANGING (渡した値。既定の処理が WM_GETMINMAXINFO を送る)、
/// WM_NCCALCSIZE (wParam 1)、最後のエラーを 0 にして、Z 順の WM_WINDOWPOSCHANGING、前面にしない活性化 (WM_ACTIVATEAPP・
/// WM_NCACTIVATE (0)・WM_ACTIVATE・フォーカス)、WM_WINDOWPOSCHANGED (隠れているので SWP_NOREDRAW を足す。既定の処理が WM_MOVE と
/// WM_SIZE を送る) の順に送る。ウィンドウは隠れたまま活性になり、見せるときの WM_SIZE と WM_MOVE はまだ送っていないまま残る。
///
/// # 契約
/// - 拒む: [`hidden_place_case`] の拒む形、他のアプリが前面でないか活性のウィンドウがあるときなら `End`
/// - 後: 移す先と、IME のウィンドウを並べ直す前 ([`crate::win::user32::Local::unsorted`]) であることを覚えて上の列を始め、TRUE @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4]) -> Result<Reply, End>)]
pub(super) fn place_framed(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, rect: [i32; 4]) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let at = ctx.at();
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    hidden_place_case(window.visible, window.style, window.menu.is_some(), window.client.is_empty()).map_err(|case| unsupported(API, case))?;
    if !ctx.dll().desktop.activation.other_app_front() {
        return Err(unsupported(API, User32Case::ForegroundOrActiveElsewhere));
    }
    ctx.dll_mut().local.unsorted = Some(handle);
    ctx.dll_mut().placing.insert(handle, spanned(rect));
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let mut steps = vec![
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after: HWND_TOP, rect, flags: PLACE_FRAMED }), Check::Nothing),
        send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: HWND_TOP, flags: PLACE_FRAMED_CALC }, Check::CalcSize(handle)),
        Step::Succeed,
    ];
    steps.extend(activated_steps(handle, Place::Hidden, Focused::Settled));
    steps.push(send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: HWND_TOP, flags: PLACED_FRAMED }, Check::Nothing));
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}
