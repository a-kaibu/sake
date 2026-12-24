//! ダイアログを終える EndDialog。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{FALSE, TRUE, unsupported};
use crate::win::args::Lresult;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::{Hwnd, User};
use crate::win::user32::destroy::{SWP_HIDDEN, SWP_HIDE};
use crate::win::user32::seq::{Check, Done, Effect, Param, Send, Step, WindowPos};
use super::{modal, modal_mut, owner};

/// # 契約
/// - 拒む: ダイアログでないウィンドウか、持ち主のある見えるダイアログなら `End`
/// - 後: 値を覚え (二度目は上書き)、開くときに止めた持ち主があれば (一度だけ) 動かして WM_ENABLE (真) を送り、(見えればフォーカスをダイアログへ戻してから) SWP_HIDEWINDOW の WM_WINDOWPOSCHANGING を送り、見えれば隠して WM_WINDOWPOSCHANGED を送って TRUE (最後のエラーは、見えるダイアログでは 0、隠れたダイアログでは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Lresult)) -> Result<Reply, End>)]
pub(super) fn end_dialog(ctx: &mut Ctx<'_, '_, User>, (hwnd, result): (Hwnd, Lresult)) -> Result<Reply, End> {
    const API: &str = "EndDialog";
    let at = ctx.at();
    if let Err(reply) = crate::win::user32::api::window_or_fail(ctx, hwnd.0, FALSE)? {
        return Ok(reply);
    }
    let handle = hwnd;
    if modal(ctx.dll(), handle).is_none() {
        return Err(unsupported(API, User32Case::EndNonDialog));
    }
    let shown = crate::win::user32::family::shown(ctx.dll(), handle);
    let held = shown || crate::win::user32::family::holds_focus(ctx.dll(), handle);
    let modal = modal_mut(ctx.dll_mut(), handle)?;
    *modal = modal.ended_with(result.0);
    let owner = modal.owner.take();
    if held && owner.is_some() {
        return Err(unsupported(API, User32Case::EndOwnedDialogHoldingFocus));
    }
    let pos = Param::Pos(WindowPos { hwnd: handle, after: 0, rect: [0; 4], flags: SWP_HIDE });
    let mut steps = owner::enable_steps(owner);
    // フォーカスを中に持つダイアログは、フォーカスをダイアログへ戻してから隠す (Windows 実機 guest/dxmenu.golden の end・
    // guest/dlgheld.golden)。
    if held {
        steps.push(Step::Focus(handle));
    }
    steps.push(Step::Send(Send { hwnd: handle, message: crate::win::user32::input::WM_WINDOWPOSCHANGING, wparam: Param::Value(0), lparam: pos, check: Check::Nothing }));
    if shown {
        let placed = Param::Placed { hwnd: handle, after: 0, flags: SWP_HIDDEN };
        steps.push(Step::Effect(Effect::Hide(handle)));
        steps.push(Step::Send(Send { hwnd: handle, message: crate::win::user32::input::WM_WINDOWPOSCHANGED, wparam: Param::Value(0), lparam: placed, check: Check::Nothing }));
        steps.push(Step::Succeed);
    }
    // 活性のダイアログは、活性もフォーカスも何も送らずに失う。壊すときの非活性の列は送らない。
    if ctx.dll().desktop.activation.active() == Some(handle) {
        steps.push(Step::Effect(Effect::Retire(handle)));
    }
    crate::win::user32::seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}
