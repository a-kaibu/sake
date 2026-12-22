//! フォーカスを移す・外す段。

use kome::ThreadId;

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::control::{self, Control, Kind};
use crate::win::user32::{Hwnd, Role, User, msg, needs};

use super::{API, ISC_SHOWUIALL, Send, Step, WM_IME_SETCONTEXT, WM_KILLFOCUS, WM_SETFOCUS};

/// フォーカスを `hwnd` へ移す段。
///
/// # 契約
/// - 拒む: 別のウィンドウからの移動、またはキューを作れなければ `End`
/// - 後: 既にそのウィンドウなら何もしない。無ければ焦点を移し、WM_IME_SETCONTEXT と WM_SETFOCUS (wParam は [`crate::win::user32::input::Desktop::partner`]) を送る段。imm32 で入力文脈を外したウィンドウは、WM_IME_SETCONTEXT の後で最後のエラーを ERROR_INVALID_HANDLE にし、WM_SETFOCUS の後で 0 にする (Windows 実機 guest/showpopcap.golden: WM_SETFOCUS に入ったときの最後のエラーが 6、次の WM_WINDOWPOSCHANGED では 0) @test(sake::guests showpopcap::the_default_host_matches_windows)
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
            ctx.dll_mut().ime.focused(thread);
            let partner = ctx.dll().desktop.partner_word();
            let context = Step::Send(Send::values(hwnd, WM_IME_SETCONTEXT, 1, ISC_SHOWUIALL));
            let set_focus = Step::Send(Send::values(hwnd, WM_SETFOCUS, partner, 0));
            if needs::ime_detached(ctx, hwnd) {
                return Ok(vec![context, Step::Error(crate::win::error::WinError::INVALID_HANDLE), set_focus, Step::Succeed]);
            }
            Ok(vec![context, set_focus])
        }
    }
}

/// 同じいちばん上の親の下の、ボタンか手続きの替えられていないコントロールの間でフォーカスを移す段。
///
/// Windows 実機: このアプリが前面なら、初めに最後のエラーが 0 になる (guest/dlgspy.golden)。他のアプリが前面なら、失う側の描き直しは
/// 最後のエラーを変えず、得る側の描き直しでは 0 (guest/ctlpaint.golden)。
///
/// # 契約
/// - 拒む: 他のウィンドウとの間の移動なら `End`
/// - 後: 既にあれば何もしない。無ければ [`focus`] と同じ。他は WM_KILLFOCUS・WM_IME_SETCONTEXT・最後のエラー 0・WM_IME_SETCONTEXT・WM_SETFOCUS の段 @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — キューか手続きの入口を作った後で止まる
pub(super) fn refocus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    msg::ensure_queue_in(ctx, thread)?;
    let focused = msg::queue(ctx.dll_mut(), thread)?.focus;
    let Some(old) = focused else { return focus(ctx, thread, hwnd) };
    if old == hwnd {
        return Ok(Vec::new());
    }
    let takes = takes_focus(ctx, old)? && takes_focus(ctx, hwnd)?;
    if !takes || ctx.dll().root(old) != ctx.dll().root(hwnd) {
        return Err(unsupported(API, User32Case::FocusFromOtherWindow));
    }
    msg::queue(ctx.dll_mut(), thread)?.focus = Some(hwnd);
    let mut steps = if ctx.dll().desktop.activation.behind() { Vec::new() } else { vec![Step::Succeed] };
    steps.extend([
        Step::Send(Send::values(old, WM_KILLFOCUS, hwnd.0, 0)),
        Step::Send(Send::values(old, WM_IME_SETCONTEXT, 0, ISC_SHOWUIALL)),
        Step::Succeed,
        Step::Send(Send::values(hwnd, WM_IME_SETCONTEXT, 1, ISC_SHOWUIALL)),
        Step::Send(Send::values(hwnd, WM_SETFOCUS, old.0, 0)),
    ]);
    Ok(steps)
}

/// フォーカスを移すときに届くものを測ったコントロールか: ボタン (手続きを替えたものも、guest/dlgspy.golden) か、手続きの替えられていないもの。
///
/// # 契約
/// - 拒む: [`crate::win::user32::control::own_control`] の拒むもの
/// - 後: 押しボタンかチェックボックスか、元の手続きのコントロールなら真 @test(sake::guests dlgspy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手続きの入口を足した後で止まる
fn takes_focus(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<bool, End> {
    if let Some(Role::Control(Control { kind: Kind::PushButton { .. } | Kind::CheckBox { .. }, .. })) = ctx.dll().window(hwnd.0).map(|window| &window.role) {
        return Ok(true);
    }
    Ok(control::own_control(ctx, hwnd)?.is_some())
}

/// フォーカスを外す段 (新しいフォーカスはこのスレッドに無い)。
///
/// # 契約
/// - 後: 焦点があれば外し、WM_KILLFOCUS (wParam は [`crate::win::user32::input::Desktop::partner`]) と WM_IME_SETCONTEXT を送る段。無ければ何もしない @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn unfocus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Vec<Step> {
    let Some(hwnd) = ctx.dll_mut().queues.get_mut(&thread).and_then(|queue| queue.focus.take()) else { return Vec::new() };
    let partner = ctx.dll().desktop.partner_word();
    vec![Step::Send(Send::values(hwnd, WM_KILLFOCUS, partner, 0)), Step::Send(Send::values(hwnd, WM_IME_SETCONTEXT, 0, ISC_SHOWUIALL))]
}

/// フォーカスを WM_KILLFOCUS を送らずに外す段。
///
/// # 契約
/// - 後: フォーカスがあれば外し、WM_IME_SETCONTEXT (0、ISC_SHOWUIALL) の段。無ければ何もしない @test(sake::guests showframed::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn drop_focus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Vec<Step> {
    let Some(hwnd) = ctx.dll_mut().queues.get_mut(&thread).and_then(|queue| queue.focus.take()) else { return Vec::new() };
    vec![Step::Send(Send::values(hwnd, WM_IME_SETCONTEXT, 0, ISC_SHOWUIALL))]
}
