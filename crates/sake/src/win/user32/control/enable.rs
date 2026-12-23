//! 使えるか (WS_DISABLED) を替えられたコントロールの動き。
//!
//! Windows 実機 (CI の Windows Server 2025、guest/sfxpress.golden の browse・combo・install):
//! - 使えなくした見える押しボタンは、すぐに二度描く。WM_PAINT は求めない。最後のエラーを 0 にするのは二度目を描いた後だけ (guest/ctlinput.golden の stopping.up)。
//! - 使えなくした見えるコンボボックスは、中の Edit と一緒に、後の WM_PAINT で描く。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::seq::{self, Done, Effect, Step};
use crate::win::user32::{Hwnd, User, family};
use crate::win::{Reply, state};

use super::{Kind, paint};

/// 種類 `kind` のコントロール `hwnd` の WM_ENABLE (`enabled` は使えるようになったか)。
///
/// # 契約
/// - 拒む: 見えるもののうち、使えるようになったものと、押しボタンとコンボボックスの他 (Windows で測っていない) は `VisibleControlRepaint`。中の Edit の無いコンボボックスは内部の不変条件の違反
/// - 後: コンボボックスは中の Edit の WS_DISABLED も同じにし (Windows 実機 guest/dxmenu.golden: 止めたコンボボックスの Edit は WM_CTLCOLORSTATIC を送る)、見えればモジュールの説明のとおりに描き直して 0 @test(sake::guests sfxpress::the_default_host_matches_windows) @test(sake::guests ctlinput::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 中の Edit を替えた後の描き直しの途中で止まる
pub(super) fn changed(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, kind: &Kind, enabled: bool) -> Result<Reply, End> {
    let shown = family::shown(ctx.dll(), hwnd);
    if shown && (enabled || !matches!(kind, Kind::PushButton { .. } | Kind::ComboBox { .. })) {
        return Err(unsupported("ControlProc", User32Case::VisibleControlRepaint));
    }
    let mut steps = Vec::new();
    if matches!(kind, Kind::ComboBox { .. }) {
        let edit = ctx.dll().window(hwnd.0).and_then(|window| window.children.first().copied()).ok_or(state("コンボボックスの中の Edit が無い"))?;
        let window = ctx.dll_mut().windows.get_mut(&edit).ok_or(state("コンボボックスの中の Edit が無い"))?;
        window.style = family::disabled_style(window.style, !enabled);
        if shown {
            steps.extend([Step::Effect(Effect::Invalidate(hwnd)), Step::Effect(Effect::Invalidate(edit))]);
        }
    } else if shown {
        steps = paint::color_steps(ctx.dll(), hwnd, false)?;
        steps.extend(paint::repaint_steps(ctx.dll(), hwnd)?);
    }
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}
