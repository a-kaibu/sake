//! ダイアログを終える EndDialog。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::args::Lresult;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::{Family, Hwnd, User};
use crate::input::{WM_ACTIVATE, WM_NCACTIVATE};
use crate::destroy::{SWP_HIDDEN, SWP_HIDE};
use crate::seq::{Check, Done, Effect, Param, Send, Step, WindowPos};
use sake::run::CodePage;
use sake::win::error::WinError;
use super::{Mode, modal, modal_mut, owner};

/// ダイアログ `hwnd` がモードレスで持ち主があれば、その持ち主。
///
/// # 契約
/// - 後: 持ち主のあるモードレスのダイアログだけ持ち主 @test(sake::guests dlgownedless::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn modeless_owner(user: &User, hwnd: Hwnd) -> Option<Hwnd> {
    if modal(user, hwnd)?.mode != Mode::Modeless {
        return None;
    }
    match user.window(hwnd.0)?.family {
        Family::Owned { owner } => Some(owner),
        Family::Top | Family::Child { .. } => None,
    }
}

/// 持ち主へ活性を返す列の、二つの Windows の記録で違う値。
#[derive(Clone, Copy)]
struct Returning {
    /// ダイアログの WM_WINDOWPOSCHANGING の後ろの窓。
    behind_dialog: u32,
    /// 持ち主の WM_WINDOWPOSCHANGING の後ろの窓。
    behind_owner: u32,
    /// 持ち主の WM_NCACTIVATE の wParam。
    front: u32,
}

/// 活性の持ち主のあるダイアログ `dialog` を終えるときに、持ち主 `owner` を活性にする段。
///
/// # 契約
/// - 後: ダイアログを非活性にし (WM_NCACTIVATE 0・WM_ACTIVATE 0、lParam は持ち主)、持ち主を活性にして WM_NCACTIVATE と WM_ACTIVATE 1 を送る段。
///   持ち主の DefWindowProcA がフォーカスを持ち主へ移す (Windows 実機 guest/dlgownedless.golden・dlgfront.golden) @test(sake::guests dlgownedless::the_default_host_matches_windows) @test(sake::guests dlgfront::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (段を並べるだけ)
fn hand_back(dialog: Hwnd, owner: Hwnd, with: Returning) -> Vec<Step> {
    let send = |hwnd, message, wparam, lparam| Step::Send(Send { hwnd, message, wparam: Param::Value(wparam), lparam: Param::Value(lparam), check: Check::Nothing });
    let moved = |hwnd, after, flags| Step::Send(Send { hwnd, message: crate::input::WM_WINDOWPOSCHANGING, wparam: Param::Value(0), lparam: Param::Pos(WindowPos { hwnd, after, rect: [0; 4], flags }), check: Check::Nothing });
    vec![
        send(dialog, WM_NCACTIVATE, 0, owner.0),
        send(dialog, WM_ACTIVATE, 0, owner.0),
        moved(dialog, with.behind_dialog, SWP_DIALOG_LOWERED),
        moved(owner, with.behind_owner, SWP_OWNER_RAISED),
        Step::Effect(Effect::Activate(owner)),
        send(owner, WM_NCACTIVATE, with.front, dialog.0),
        send(owner, WM_ACTIVATE, 1, dialog.0),
    ]
}

/// 持ち主へ活性を戻した後の最後のエラー。作るときの活性化 ([`super::show::activation_error`]) と英語の Windows で違う。
///
/// # 契約
/// - 後: 日本語の Windows (808 の測定) は ERROR_FILE_NOT_FOUND、英語の Windows (CI) は ERROR_SUCCESS @test(sake::guests dlgownedless::the_default_host_matches_windows)
///
/// 篩型で絞らない: コードページはどちらでも (比べるだけ)
const fn handed_back_error(code_page: CodePage) -> WinError {
    match code_page {
        CodePage::Japanese => WinError::FILE_NOT_FOUND,
        CodePage::Western => WinError::SUCCESS,
    }
}

/// 持ち主へ活性を返す前面のダイアログを隠した WM_WINDOWPOSCHANGED の旗 ([`SWP_HIDDEN`] の記録の無い 0x20000000 が無い。guest/dlgfront.golden)。
const SWP_HIDDEN_FRONT: u32 = 0x1897;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE。
const SWP_DIALOG_LOWERED: u32 = 0x0013;
/// SWP_NOSIZE | SWP_NOMOVE。
const SWP_OWNER_RAISED: u32 = 0x0003;

/// モーダルのダイアログ `hwnd` を、隠さず何も送らずに、値 `result` で終わったものにする。輪は次にメッセージを渡し終えたときに、
/// 見えるまま壊す (comctl32 のプロパティシートの輪は EndDialog を呼ばずに DestroyWindow する。Windows 実機 guest/sheetone.golden)。
///
/// # 契約
/// - 拒む: 持ち主の無いモーダルのダイアログでなければ `End`
/// - 後: 値を覚えて TRUE @test(sake::guests sheetone::the_default_host_matches_windows)
/// - 変える: ctx
pub(crate) fn finish_dialog(ctx: &mut Ctx<'_, '_, User>, (hwnd, result): (Hwnd, Lresult)) -> Result<Reply, End> {
    const API: &str = "FinishDialog";
    if modal(ctx.dll(), hwnd).is_none_or(|modal| modal.owner.is_some()) {
        return Err(unsupported(API, User32Case::EndNonDialog));
    }
    let modal = modal_mut(ctx.dll_mut(), hwnd)?;
    *modal = modal.ended_with(result.0);
    Ok(Reply::Return(TRUE))
}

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
    if let Err(reply) = crate::api::window_or_fail(ctx, hwnd.0, FALSE)? {
        return Ok(reply);
    }
    let handle = hwnd;
    if modal(ctx.dll(), handle).is_none() {
        return Err(unsupported(API, User32Case::EndNonDialog));
    }
    let shown = crate::family::shown(ctx.dll(), handle);
    let owned = modeless_owner(ctx.dll(), handle);
    let held = shown || crate::family::holds_focus(ctx.dll(), handle);
    let modal = modal_mut(ctx.dll_mut(), handle)?;
    *modal = modal.ended_with(result.0);
    let owner = modal.owner.take();
    // 持ち主を止めて開いた、見えて活性のモーダルは、隠してから持ち主へ活性を返す (guest/dlgfront.golden・dlgsplash.golden)。
    let returned = owner.filter(|_| shown && ctx.dll().desktop.activation.active() == Some(handle));
    let owner_shown = owned.is_some_and(|owner| ctx.dll().window(owner.0).is_some_and(crate::Window::visible));
    if held && returned.is_none() && (owner.is_some() || (owned.is_some() && (shown || owner_shown))) {
        return Err(unsupported(API, User32Case::EndOwnedDialogHoldingFocus));
    }
    let pos = Param::Pos(WindowPos { hwnd: handle, after: 0, rect: [0; 4], flags: SWP_HIDE });
    let mut steps = owner::enable_steps(owner);
    // フォーカスを中に持つダイアログは、フォーカスをダイアログへ戻してから隠す (Windows 実機 guest/dxmenu.golden の end・
    // guest/dlgheld.golden)。
    if held {
        steps.push(Step::Focus(handle));
    }
    steps.push(Step::Send(Send { hwnd: handle, message: crate::input::WM_WINDOWPOSCHANGING, wparam: Param::Value(0), lparam: pos, check: Check::Nothing }));
    if shown {
        let flags = if returned.is_some() { SWP_HIDDEN_FRONT } else { SWP_HIDDEN };
        let placed = Param::Placed { hwnd: handle, after: 0, flags };
        steps.push(Step::Effect(Effect::Hide(handle)));
        steps.push(Step::Send(Send { hwnd: handle, message: crate::input::WM_WINDOWPOSCHANGED, wparam: Param::Value(0), lparam: placed, check: Check::Nothing }));
        steps.push(Step::Succeed);
    }
    // 活性の持ち主のあるモードレスのダイアログは持ち主を活性にする。他の活性のダイアログは、活性もフォーカスも何も送らずに失う。
    // 壊すときの非活性の列は送らない。
    if ctx.dll().desktop.activation.active() == Some(handle) {
        match (returned, owned) {
            (Some(owner), _) => {
                // 他のアプリが前面のままなら、持ち主の WM_NCACTIVATE は 0。
                let front = u32::from(!ctx.dll().desktop.activation.behind());
                steps.extend(hand_back(handle, owner, Returning { behind_dialog: crate::input::api::OTHER_APP_WINDOW, behind_owner: handle.0, front }));
            }
            (None, Some(owner)) if held => {
                steps.extend(hand_back(handle, owner, Returning { behind_dialog: 0, behind_owner: 0, front: 0 }));
                steps.push(Step::Error(handed_back_error(ctx.core().code_page)));
            }
            (None, Some(_) | None) => steps.push(Step::Effect(Effect::Retire(handle))),
        }
    }
    crate::seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}
