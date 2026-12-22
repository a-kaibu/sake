//! 列の段のうち、フォーカスをウィンドウへ移すものの中身。

use kome::ThreadId;

use super::{API, ISC_SHOWUIALL, Send, Step, WM_IME_SETCONTEXT, WM_SETFOCUS};
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::{Hwnd, User, msg, needs};

/// フォーカスを `hwnd` へ移す段。
///
/// # 契約
/// - 拒む: 別のウィンドウからの移動、またはキューを作れなければ `End`
/// - 後: 既にそのウィンドウなら何もしない。無ければ焦点を移し、WM_IME_SETCONTEXT と WM_SETFOCUS (wParam は [`crate::win::user32::input::Desktop::partner`]) を送る段。imm32 で入力文脈を外したウィンドウは、WM_IME_SETCONTEXT の後で最後のエラーを ERROR_INVALID_HANDLE にする (Windows 実機 guest/showpopcap.golden。0 に戻すのは [`settle`]) @test(sake::guests showpopcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — キューを作った後で止まる
pub(super) fn focus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    msg::ensure_queue_in(ctx, thread)?;
    let queue = msg::queue(ctx.dll_mut(), thread)?;
    // 借りた欄を読みながら同じ欄へ書くと Flux が止まるので、先に写す。
    let focused = queue.focus;
    match focused {
        Some(current) if current == hwnd => Ok(Vec::new()),
        Some(_) => Err(unsupported(API, User32Case::FocusFromOtherWindow)),
        None => {
            queue.focus = Some(hwnd);
            let partner = ctx.dll().desktop.partner_word();
            let context = Step::Send(Send::values(hwnd, WM_IME_SETCONTEXT, 1, ISC_SHOWUIALL));
            let set_focus = Step::Send(Send::values(hwnd, WM_SETFOCUS, partner, 0));
            if needs::ime_detached(ctx, hwnd) {
                return Ok(vec![context, Step::Error(crate::win::error::WinError::INVALID_HANDLE), set_focus]);
            }
            Ok(vec![context, set_focus])
        }
    }
}

/// `hwnd` が活性のままで、スレッドにフォーカスが無ければ [`focus`]。
///
/// # 契約
/// - 拒む: [`focus`] の拒むものなら `End`
/// - 後: 上の動きの段。活性でないかフォーカスがあれば空 @test(sake::guests showpopcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — キューを作った後で止まる
pub(super) fn focus_if_none(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let active = ctx.dll().desktop.activation.active() == Some(hwnd);
    let none = ctx.dll().queues.get(&thread).is_none_or(|queue| queue.focus.is_none());
    if active && none { focus(ctx, thread, hwnd) } else { Ok(Vec::new()) }
}

/// `hwnd` が imm32 で入力文脈を外したウィンドウなら、フォーカスを移して ERROR_INVALID_HANDLE になった最後のエラーを 0 に戻す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 外したウィンドウなら最後のエラーは 0、他は変えない @test(sake::guests showpopcap::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
pub(super) fn settle(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(), End> {
    if needs::ime_detached(ctx, hwnd) {
        ctx.set_last_error(crate::win::error::WinError::SUCCESS)?;
    }
    Ok(())
}
