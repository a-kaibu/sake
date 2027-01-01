//! 使えるか (WS_DISABLED) を替えられたコントロールの動き。
//!
//! Windows 実機 (CI の Windows Server 2025、guest/sfxpress.golden の browse・combo・install):
//! - 使えるかを替えた見える押しボタンは、すぐに二度描く (使えるようにした方は guest/sheetapply.golden)。WM_PAINT は求めない。最後のエラーを 0 にするのは二度目を描いた後だけ (guest/ctlinput.golden の stopping.up)。
//! - 使えなくした見えるコンボボックスは、中の Edit と一緒に、後の WM_PAINT で描く。

use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::seq::{self, Done, Effect, Send, Step, Words};
use crate::{Hwnd, User};
use sake::win::{Reply, state};
use sake::win::api::FALSE;

use super::{Kind, paint};

/// 種類 `kind` のコントロール `hwnd` の WM_ENABLE (`enabled` は使えるようになったか)。
///
/// # 契約
/// - 拒む: 見えるもののうち、押しボタンと、使えなくしたコンボボックスの他 (Windows で測っていない) は `VisibleControlRepaint`。中の Edit の無いコンボボックスは内部の不変条件の違反
/// - 後: コンボボックスは中の Edit の WS_DISABLED も同じにし (Windows 実機 guest/dxmenu.golden: 止めたコンボボックスの Edit は WM_CTLCOLORSTATIC を送る)、見えればモジュールの説明のとおりに描き直して 0 @test(sake::guests sfxpress::the_default_host_matches_windows) @test(sake::guests ctlinput::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests sheetapply::the_default_host_matches_windows)
pub(super) fn changed(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, kind: &Kind, enabled: bool) -> Result<Reply, End> {
    let shown = ctx.dll().windows.shown(hwnd);
    if shown && !(matches!(kind, Kind::PushButton { .. } | Kind::OwnerButton) || matches!(kind, Kind::ComboBox { .. }) && !enabled) {
        return Err(unsupported("ControlProc", User32Case::VisibleControlRepaint));
    }
    let mut steps = Vec::new();
    if matches!(kind, Kind::ComboBox { .. }) {
        let edit = ctx.dll().window(hwnd.0).and_then(|window| window.children.first().copied()).ok_or(state("コンボボックスの中の Edit が無い"))?;
        let window = ctx.dll_mut().windows.get_mut(edit).ok_or(state("コンボボックスの中の Edit が無い"))?;
        window.style = sake_user32_core::styles::disabled(window.style, !enabled);
        if shown {
            steps.extend([Step::Effect(Effect::Invalidate(hwnd)), Step::Effect(Effect::Invalidate(edit))]);
        }
    } else if shown {
        steps = paint::color_steps(ctx.dll(), hwnd, false)?;
        // 親の描くボタンは、色の問いの後に一度だけ描かせる (guest/ownerbutton.golden の disable)。
        if matches!(kind, Kind::OwnerButton) {
            steps = vec![super::owner::color_ask(ctx.dll(), hwnd)?];
        }
        steps.extend(paint::repaint_steps(ctx.dll(), hwnd)?);
    }
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 使えなくする EnableWindow の段。`was_disabled` は前から止まっていたか。
///
/// WM_CANCELMODE は止まっているウィンドウにも、様式を替える前に送る (Windows 実機 guest/enabletop.golden)。フォーカスを持つ ScrollBar と
/// 押しボタンは様式を替える前にフォーカスを外す (guest/scrollmsg.golden の disable の後の focus、guest/sheetwizard.golden の戻る・次へ)。
///
/// # 契約
/// - 拒む: フォーカスを持つ ScrollBar と押しボタンの他を止めるなら `DisableFocusedControl`
/// - 後: (止めるなら WM_CANCELMODE →) フォーカスを外す → 様式を替える → WM_ENABLE の段 @test(sake::guests enabletop::the_default_host_matches_windows) @test(sake::guests scrollmsg::the_default_host_matches_windows) @test(sake::guests sheetwizard::the_default_host_matches_windows)
pub(crate) fn disable_steps(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, was_disabled: bool) -> Result<Vec<Step>, End> {
    let focused = !was_disabled && ctx.dll().queues.get(&ctx.thread()).and_then(|queue| queue.focus.hwnd()) == Some(hwnd);
    let button = matches!(ctx.dll().roles.of(hwnd), crate::Role::Control(control) if matches!(control.kind, super::Kind::PushButton { .. }));
    if focused && !button && !super::pressing::scroll(ctx.dll(), hwnd) {
        return Err(unsupported("EnableWindow", User32Case::DisableFocusedControl));
    }
    let send = |message: u32, wparam: u32| Step::Send(Send::values(hwnd, Words { message, wparam, lparam: 0 }));
    let mut steps = vec![send(crate::family::WM_CANCELMODE, 0)];
    steps.extend(focused.then_some(Step::Unfocus));
    if !was_disabled {
        steps.extend([Step::Effect(Effect::Disabled { hwnd, disabled: true }), send(crate::family::WM_ENABLE, FALSE)]);
    }
    Ok(steps)
}
