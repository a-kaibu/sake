//! コントロールの WM_SETTEXT。

use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use sake::win::callback::{Arg, Then};
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use sake_user32_core::control::route::{Control as Seen, Repaints, SetText, set_text};
use sake_user32_core::wm::WM_SETTEXT;

use super::{edit, messages, paint};
use crate::{Encoding, Hwnd, User};

/// コントロール `handle` の文字を `lparam` のものに替える。文字を持つのは `text_owner` (コンボボックスは中の Edit)。
///
/// # 契約
/// - 拒む: [`set_text`] の拒むもの、読めない文字
/// - 後: 文字を替えて TRUE @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests staticset::the_default_host_matches_windows)
pub(super) fn set(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, control: Seen<'_>, (text_owner, encoding): (Hwnd, Encoding), (wparam, lparam): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ControlProc";
    let what = set_text(control).map_err(|case| unsupported(API, case))?;
    if what == SetText::Forward {
        return crate::api::send(ctx, text_owner, WM_SETTEXT, Arg::Value(wparam), Arg::Value(lparam), Then::Result);
    }
    let title = match messages::message_text(ctx, API, encoding, lparam)? {
        Ok(title) => title,
        Err(reply) => return Ok(reply),
    };
    match what {
        SetText::Forward => Err(state("コンボボックスの文字は中の Edit へ送る")),
        SetText::Edit { in_combo } => edit::set_text(ctx, handle, title, in_combo),
        SetText::Store { repaints } => {
            ctx.dll_mut().windows.get_mut(text_owner).ok_or(state("文字を持つウィンドウが無い"))?.text = title;
            let mut steps = paint::repaint_steps(ctx.dll(), handle)?;
            match repaints {
                Repaints::Once => {}
                Repaints::Twice => steps.extend(steps.clone()),
            }
            let thread = ctx.at().thread;
            crate::seq::run(ctx, thread, steps, crate::seq::Done::Value(TRUE))
        }
    }
}
