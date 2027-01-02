//! ダイアログを手前にする形と、隠れたダイアログを動かす形。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

use crate::cases::User32Case;
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::{Hwnd, User};
use super::{spanned, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, OTHER_APP_WINDOW, SWP_ZORDER_HIDDEN, SWP_NOZORDER, SWP_NOREDRAW, HWND_TOP, HWND_TOPMOST, SWP_ORDER_ONLY, WS_EX_TOPMOST};

/// 見えるダイアログ `handle` を、活性も位置も替えずに常に手前 (WS_EX_TOPMOST) にする (SetWindowPos の HWND_TOPMOST と
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE)。
///
/// Windows 実機 (guest/dxclick.golden の topmost): WM_WINDOWPOSCHANGING と WM_WINDOWPOSCHANGED だけを送る。
///
/// # 契約
/// - 拒む: 見えるダイアログでないか、もう WS_EX_TOPMOST なら `End`
/// - 後: 一番前へ出し、WS_EX_TOPMOST を立てて TRUE。最後のエラーは 0 @test(sake::guests dxclick::the_default_host_matches_windows)
pub(super) fn make_topmost(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let thread = ctx.at().thread;
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if !window.visible() || !matches!(ctx.dll().roles.of(handle), crate::Role::Dialog(_)) || window.ex_style & WS_EX_TOPMOST != 0 {
        return Err(unsupported(API, User32Case::OtherZOrder));
    }
    let value = window.ex_style | WS_EX_TOPMOST;
    ctx.set_last_error(WinError::SUCCESS)?;
    let send = |message, lparam| Step::Send(Send { hwnd: handle, message, wparam: Param::Value(0), lparam, check: Check::Nothing });
    let steps = vec![
        send(WM_WINDOWPOSCHANGING, Param::Pos(WindowPos { hwnd: handle, after: HWND_TOPMOST, rect: [0; 4], flags: SWP_ORDER_ONLY })),
        Step::Effect(Effect::ExStyle { hwnd: handle, value }),
        Step::Effect(Effect::Raise(handle)),
        send(WM_WINDOWPOSCHANGED, Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_ORDER_ONLY | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE }),
        Step::Effect(Effect::Arranged),
    ];
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 隠れたダイアログ `handle` を `rect` の左上へ動かして活性にする (SetWindowPos の旗 `flags`: SWP_NOSIZE | SWP_NOZORDER か、HWND_TOP と SWP_NOSIZE。WM_INITDIALOG の中)。
///
/// Windows 実機 (guest/dxmenu.golden と guest/dxmenuja.golden の move): WM_WINDOWPOSCHANGING (渡した値) と、Z 順の WM_WINDOWPOSCHANGING、
/// SWP_NOZORDER なら Z 順の WM_WINDOWPOSCHANGED (もう動いた後の位置。Z 順も変える HWND_TOP では送らず、代わりに初めと終わりの
/// 後ろの窓が NULL ではなく他のアプリのウィンドウ)、前面にしない活性化 (WM_ACTIVATEAPP・WM_NCACTIVATE (0)・WM_ACTIVATE・フォーカス) の後、
/// WM_WINDOWPOSCHANGED (既定の処理が WM_MOVE を送る) を送る。最後のエラーは 0 になる。
///
/// # 契約
/// - 拒む: 見えるダイアログ、同じ位置、他のアプリが前面か活性のウィンドウがあるときなら `End`
/// - 後: 上の列を始めて TRUE @test(sake::guests dxmenu::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4], u32) -> Result<Reply, End>)]
pub(super) fn move_dialog(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, rect: [i32; 4], flags: u32) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let at = ctx.at();
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let [left, top, _, _] = rect;
    let current = window.window;
    if window.visible() || (current.left, current.top) == (left, top) {
        return Err(unsupported(API, User32Case::VisibleOrFrameless));
    }
    if !ctx.dll().desktop.activation.focused() || ctx.dll().desktop.activation.active().is_some() {
        return Err(unsupported(API, User32Case::ForegroundOrActiveElsewhere));
    }
    let [_, _, width, height] = seq::position(current);
    ctx.set_last_error(WinError::SUCCESS)?;
    ctx.dll_mut().placing.insert(handle, spanned([left, top, width, height]));
    let send = |message, wparam, lparam| Step::Send(Send { hwnd: handle, message, wparam, lparam, check: Check::Nothing });
    let keeps_order = flags & SWP_NOZORDER != 0;
    let after = if keeps_order { HWND_TOP } else { OTHER_APP_WINDOW };
    let ordered = keeps_order.then(|| send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_ZORDER_HIDDEN }));
    let mut steps = vec![send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after, rect, flags }))];
    steps.extend(crate::input::activated_steps(handle, crate::input::Place::Behind, crate::input::Focused::Settled));
    // 活性にした直後 (初めの WM_WINDOWPOSCHANGING・Z 順の WM_WINDOWPOSCHANGING・活性化の段の後) に動く。
    steps.splice(3..3, std::iter::once(Step::Effect(Effect::Slide(handle))).chain(ordered));
    steps.push(send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after, flags: flags | SWP_NOREDRAW | seq::SWP_NOCLIENTSIZE }));
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}
