//! フォーカスを移す段と外す段。

use kome::ThreadId;

use super::{API, ISC_SHOWUIALL, Send, Step, WM_IME_SETCONTEXT, WM_KILLFOCUS, WM_SETFOCUS};
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::{Hwnd, User};

/// フォーカスを `hwnd` へ移す段。
///
/// # 契約
/// - 拒む: 別の一番上の親の下のウィンドウからの移動、またはキューを作れなければ `End`
/// - 後: 既にそのウィンドウなら何もしない。同じ一番上の親の下のウィンドウからは [`switch_focus`]。無ければ焦点を移し、見えていれば入力文脈の状態の窓を開いたことにし ([`crate::win::user32::Window::ime_status_open`])、WM_IME_SETCONTEXT と WM_SETFOCUS (wParam は [`crate::win::user32::input::Desktop::partner`]) を送る段。imm32 で入力文脈を外したウィンドウは、WM_IME_SETCONTEXT の後で最後のエラーを ERROR_INVALID_HANDLE にし、WM_SETFOCUS の後で 0 にする (Windows 実機 guest/showpopcap.golden: WM_SETFOCUS に入ったときの最後のエラーが 6、次の WM_WINDOWPOSCHANGED では 0) @test(sake::guests showpopcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — キューを作った後で止まる
pub(super) fn focus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    crate::win::user32::msg::ensure_queue_in(ctx, thread)?;
    // 借りた欄を読みながら同じ欄へ書くと Flux が止まるので、先に写す。
    let focused = crate::win::user32::msg::queue(ctx.dll_mut(), thread)?.focus;
    match focused {
        Some(current) if current == hwnd => Ok(Vec::new()),
        Some(current) if ctx.dll().root(current) == ctx.dll().root(hwnd) => switch_focus(ctx, thread, current, hwnd),
        // 同じ組のウィンドウの間で活性が移った後 (guest/wizshow.golden の active.form)。
        Some(current) if ctx.dll().desktop.activation.active() == Some(hwnd) => switch_focus(ctx, thread, current, hwnd),
        Some(_) => Err(unsupported(API, User32Case::FocusFromOtherWindow)),
        None => {
            crate::win::user32::msg::queue(ctx.dll_mut(), thread)?.focus = Some(hwnd);
            if let Some(window) = ctx.dll_mut().windows.get_mut(&hwnd) {
                window.ime_status_open = window.visible;
            }
            let partner = ctx.dll().desktop.partner_word();
            let context = Step::Send(Send::values(hwnd, WM_IME_SETCONTEXT, 1, ISC_SHOWUIALL));
            let set_focus = Step::Send(Send::values(hwnd, WM_SETFOCUS, partner, 0));
            if crate::win::user32::needs::ime_detached(ctx, hwnd) {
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
    if crate::win::user32::needs::ime_detached(ctx, hwnd) {
        ctx.set_last_error(crate::win::error::WinError::SUCCESS)?;
    }
    Ok(())
}

/// フォーカスを `hwnd` へ移す段 `steps` に、終わりの最後のエラーの扱い ([`settle`] と同じ) を足したもの。
///
/// # 契約
/// - 後: 入力文脈を外したウィンドウなら `steps` の後に [`Step::Succeed`]、他は `steps` のまま @test(sake::guests showpopcap::the_default_host_matches_windows)
pub(super) fn settled(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, mut steps: Vec<Step>) -> Vec<Step> {
    if crate::win::user32::needs::ime_detached(ctx, hwnd) {
        steps.push(Step::Succeed);
    }
    steps
}

/// 同じスレッドの中で、フォーカスを `current` から `hwnd` へ移す段。
///
/// Windows 実機 (guest/dxmenu.golden): ダイアログとその子の間では、WM_KILLFOCUS (移る先)・WM_IME_SETCONTEXT (0) を元へ、
/// WM_IME_SETCONTEXT (1)・WM_SETFOCUS (元) を先へ送る。先の WM_IME_SETCONTEXT の既定の処理は WM_IME_NOTIFY を送らない。
/// 失う側の描き直しは最後のエラーを変えず、得る側の描き直しでは 0 (guest/ctlpaint.golden)。一番上の親が違うウィンドウの間では、元への
/// WM_IME_SETCONTEXT の前に 0 になる (guest/wizshow.golden)。
///
/// # 契約
/// - 拒む: 待ち行列が無ければ内部の不変条件の違反。imm32 で入力文脈を外したウィンドウなら `End` (測っていない)
/// - 後: フォーカスを替え、上の四つを送る段と、間に最後のエラーを 0 にする段 @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ち行列を引く途中で止まる
fn switch_focus(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, current: Hwnd, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    if crate::win::user32::needs::ime_detached(ctx, hwnd) || crate::win::user32::needs::ime_detached(ctx, current) {
        return Err(unsupported(API, User32Case::FocusFromOtherWindow));
    }
    crate::win::user32::msg::queue(ctx.dll_mut(), thread)?.focus = Some(hwnd);
    if let Some(window) = ctx.dll_mut().windows.get_mut(&hwnd) {
        window.ime_status_open = false;
    }
    let mut leave = [Step::Send(Send::values(current, WM_IME_SETCONTEXT, 0, ISC_SHOWUIALL)), Step::Succeed];
    if ctx.dll().root(current) != ctx.dll().root(hwnd) {
        leave.reverse();
    }
    let [first, second] = leave;
    Ok(vec![
        Step::Send(Send::values(current, WM_KILLFOCUS, hwnd.0, 0)),
        first,
        second,
        Step::Send(Send::values(hwnd, WM_IME_SETCONTEXT, 1, ISC_SHOWUIALL)),
        Step::Send(Send::values(hwnd, WM_SETFOCUS, current.0, 0)),
    ])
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
