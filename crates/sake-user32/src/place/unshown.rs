//! 隠れた重なる窓を置くか、見せる形。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

use crate::cases::User32Case;
use crate::seq::{self, Check, Done, Effect, Param, Step};
use crate::{Hwnd, Rect, User};
use super::{sending, changing, spanned, WM_NCCALCSIZE, WM_NCPAINT, WM_ERASEBKGND, WM_WINDOWPOSCHANGED, OTHER_APP_WINDOW, SHOWN_IN_PLACE, SWP_NOMOVE, SWP_NOREDRAW, WS_CHILD, HiddenPlace, SHOW_KEEP_SIZE};

/// 隠れた重なるウィンドウを、今と同じ左上 (旗 0 なら同じ大きさ) へ置いて活性にするか、活性のウィンドウを見せる。
///
/// Windows 実機 (guest/dxutwin.golden): 初めに最後のエラーを 0 にする。旗 0 は WM_WINDOWPOSCHANGING (渡した値、既定の処理が
/// WM_GETMINMAXINFO を送る) の後、Z 順の WM_WINDOWPOSCHANGING と、前面にしない活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE (0)・
/// WM_ACTIVATE・フォーカス) だけを送り、WM_WINDOWPOSCHANGED は送らない。SWP_NOSIZE | SWP_SHOWWINDOW は WM_WINDOWPOSCHANGING・
/// WM_NCPAINT・WM_ERASEBKGND・WM_WINDOWPOSCHANGED を送る。
///
/// # 契約
/// - 拒む: 見えるか題名の欄の無いか重なるウィンドウでない、左上か (旗 0 で) 大きさが変わる、旗 0 で他のアプリが前面か活性のウィンドウがある、見せるのに活性でないなら `Unsupported`
/// - 後: 上の列を始めて TRUE @test(sake::guests dxutwin::the_default_host_matches_windows)
/// - 順序: 移す先を覚えてから列を始める
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4], HiddenPlace) -> Result<Reply, End>)]
pub(super) fn place_hidden(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, rect: [i32; 4], shape: HiddenPlace) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let at = ctx.at();
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if window.visible() || window.style & crate::frame::WS_CAPTION != crate::frame::WS_CAPTION || window.style & (crate::frame::WS_POPUP | WS_CHILD) != 0 {
        return Err(unsupported(API, User32Case::VisibleOrFrameless));
    }
    let [left, top, _, _] = rect;
    let current = window.window;
    let target = match shape {
        HiddenPlace::Activated => spanned(rect),
        HiddenPlace::Shown => Rect { left, top, ..current }};
    let grows = target != current;
    if (left, top) != (current.left, current.top) || grows && shape == HiddenPlace::Shown {
        return Err(unsupported(API, User32Case::HiddenPlaceMoves));
    }
    let desktop = &ctx.dll().desktop;
    let ready = match shape {
        HiddenPlace::Activated => desktop.activation.focused() && desktop.activation.active().is_none(),
        HiddenPlace::Shown => desktop.activation.active() == Some(handle)};
    if !ready {
        return Err(unsupported(API, User32Case::ForegroundOrActiveElsewhere));
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| sending(handle, message, wparam, lparam, check);
    let mut steps = vec![changing(handle, rect, if shape == HiddenPlace::Shown { SHOW_KEEP_SIZE } else { 0 })];
    if !grows {
        steps.push(Step::Effect(Effect::Unplace(handle)));
    }
    match shape {
        HiddenPlace::Activated => {
            if grows {
                steps.push(send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: OTHER_APP_WINDOW, flags: 0 }, Check::CalcSize(handle)));
            }
            steps.extend(crate::input::activated_steps(handle, crate::input::Place::Behind, crate::input::Focused::Settled));
            if grows {
                steps.push(send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_NOMOVE | SWP_NOREDRAW | seq::SWP_NOCLIENTMOVE }, Check::Nothing));
            }
        }
        HiddenPlace::Shown => steps.extend([
            Step::Effect(Effect::Show(handle)),
            send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
            send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
            send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SHOWN_IN_PLACE }, Check::Nothing),
            Step::Effect(Effect::Arranged),
        ])}
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}
