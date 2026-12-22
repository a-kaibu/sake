//! SetFocus: フォーカスのウィンドウを移す列。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::input::{self, OTHER_APP_THREAD, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGING};
use crate::win::user32::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::win::user32::{Hwnd, User};
use crate::win::{Reply, state};
use super::api::{OTHER_APP_WINDOW, own_window};

/// フォーカスの無いスレッドで、いちばん上の親 `root` の子孫 `child` へフォーカスを移す段。
///
/// Windows 実機 (guest/bootdlg.golden の setfocus.null、他のアプリが前面): 隠れた `root` を、前面にしないまま活性にする
/// (WM_WINDOWPOSCHANGING (Z 順だけ)・WM_ACTIVATEAPP・WM_NCACTIVATE (0)・WM_ACTIVATE)。最後のエラーは 0 になってから、終わりに
/// ERROR_INVALID_HANDLE。
///
/// # 契約
/// - 拒む: このアプリが前面でないか、活性のウィンドウがあるか、`root` が見えるか枠の無いウィンドウならその場合
/// - 後: 上の順の段と、`child` へのフォーカスの段 @test(sake::guests bootdlg::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn focus_child_steps(user: &User, root: Hwnd, child: Hwnd) -> Result<Vec<Step>, User32Case> {
    if !user.desktop.activation.focused() || user.desktop.activation.active().is_some() || user.window(root.0).is_none_or(|window| window.visible || window.window == window.client) {
        return Err(User32Case::InactiveWindow);
    }
    let send = |message, wparam, lparam| Step::Send(Send { hwnd: root, message, wparam, lparam, check: Check::Nothing });
    Ok(vec![
        Step::Succeed,
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: root, after: OTHER_APP_WINDOW, rect: [0; 4], flags: input::SWP_ZORDER })),
        Step::Effect(Effect::ActivateBehind(root)),
        send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(OTHER_APP_THREAD)),
        send(WM_NCACTIVATE, Param::Value(0), Param::Value(0)),
        send(WM_ACTIVATE, Param::Value(1), Param::Value(0)),
        Step::Focus(child),
        Step::Error(crate::win::error::WinError::INVALID_HANDLE),
    ])
}

/// # 契約
/// - 拒む: NULL、呼んだスレッドのウィンドウでない、同じ親のコントロールの間でないフォーカスの移動、活性でないウィンドウ ([`focus_child_steps`] の移せる子の他) なら `End`
/// - 後: もうフォーカスがあればそのハンドル。同じ親のコントロールの間なら移して前のハンドル。フォーカスが無く活性なら、フォーカスを移す列を始める @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 呼んだスレッドの待ち行列を作った後で拒む
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn set_focus(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetFocus";
    if hwnd == 0 {
        return Err(unsupported(API, User32Case::NullFocus));
    }
    own_window(ctx, API, hwnd)?;
    let handle = Hwnd(hwnd);
    crate::win::user32::msg::ensure_queue_in(ctx, at.thread)?;
    let current = crate::win::user32::msg::queue(ctx.dll_mut(), at.thread)?.focus;
    let root = ctx.dll().root(handle).ok_or(state("フォーカスを移すウィンドウが無い"))?;
    match current {
        Some(focus) if focus == handle => Ok(Reply::Return(hwnd)),
        Some(focus) => seq::run(ctx, at.thread, vec![Step::Refocus(handle)], Done::Value(focus.0)),
        None if root != handle => {
            let steps = focus_child_steps(ctx.dll(), root, handle).map_err(|case| unsupported(API, case))?;
            seq::run(ctx, at.thread, steps, Done::Value(0))
        }
        None if ctx.dll().desktop.activation.active() == Some(handle) => seq::run(ctx, at.thread, vec![Step::Focus(handle), Step::FocusSettled(handle)], Done::Value(0)),
        None => Err(unsupported(API, User32Case::InactiveWindow)),
    }
}
