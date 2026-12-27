//! 使えるか (WS_DISABLED) を替えられたコントロールの動き。
//!
//! Windows 実機 (CI の Windows Server 2025、guest/sfxpress.golden の browse・combo・install):
//! - 使えるかを替えた見える押しボタンは、すぐに二度描く (使えるようにした方は guest/sheetapply.golden)。WM_PAINT は求めない。最後のエラーを 0 にするのは二度目を描いた後だけ (guest/ctlinput.golden の stopping.up)。
//! - 使えなくした見えるコンボボックスは、中の Edit と一緒に、後の WM_PAINT で描く。

use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::seq::{self, Done, Effect, Step};
use crate::{Hwnd, User, family};
use sake::win::{Reply, state};

use super::{Kind, paint};

/// 種類 `kind` のコントロール `hwnd` の WM_ENABLE (`enabled` は使えるようになったか)。
///
/// # 契約
/// - 拒む: 見えるもののうち、押しボタンと、使えなくしたコンボボックスの他 (Windows で測っていない) は `VisibleControlRepaint`。中の Edit の無いコンボボックスは内部の不変条件の違反
/// - 後: コンボボックスは中の Edit の WS_DISABLED も同じにし (Windows 実機 guest/dxmenu.golden: 止めたコンボボックスの Edit は WM_CTLCOLORSTATIC を送る)、見えればモジュールの説明のとおりに描き直して 0 @test(sake::guests sfxpress::the_default_host_matches_windows) @test(sake::guests ctlinput::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests sheetapply::the_default_host_matches_windows)
pub(super) fn changed(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, kind: &Kind, enabled: bool) -> Result<Reply, End> {
    let shown = family::shown(ctx.dll(), hwnd);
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
