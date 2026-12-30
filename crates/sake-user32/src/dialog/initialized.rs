//! WM_INITDIALOG の戻った後を進める殻。分かれは [`sake_user32_core::dialog::begin`]。

use kome::ThreadId;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state};
use sake_user32_core::dialog::begin as plan;

use super::{DialogStep, child, show};
use crate::cases::User32Case;
use crate::control;
use crate::derived::{UIS_INITIALIZE, WM_CHANGEUISTATE};
use crate::then::UserThen;
use crate::{Hwnd, User};

/// WS_VISIBLE。
const WS_VISIBLE: u32 = 0x1000_0000;

/// WM_INITDIALOG の答え `result` を受けた後を進める。
///
/// # 契約
/// - 拒む: [`plan::after_init`] の拒むもの、DefDlgProcA でない手続きなら `End`
/// - 後: プロセスで最初のダイアログなら答えによらず最後のエラーを 0 にする (Windows 実機 guest/dlgcombo.golden・dlgowner.golden。riched32.dll を
///   先に読み込んでいればしない。dlgfirst.golden)。その後は [`plan::AfterInit`] の通りに進む @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgmodeless::the_default_host_matches_windows) @test(sake::guests dlgtemplatechild::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 覚えを変えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn initialized(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, result: u32) -> Result<Reply, End> {
    const API: &str = "DialogBoxParamA";
    let after = plan::after_init(ctx.dll_mut(), hwnd, result).map_err(|case| unsupported(API, case))?;
    let rich = crate::needs::table_loaded(ctx, "riched32");
    if ctx.dll_mut().local.metrics.first_dialog(rich) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    match after {
        plan::AfterInit::Child => {
            let visible = visible_template(ctx, hwnd)?;
            child::show(ctx, thread, hwnd, visible)
        }
        plan::AfterInit::Modeless { asked } => {
            let visible = visible_template(ctx, hwnd)?;
            show::modeless(ctx, thread, hwnd, asked, visible)
        }
        plan::AfterInit::Show => show::start(ctx, thread, hwnd),
        plan::AfterInit::Ended => {
            let own = control::own_dialog(ctx, hwnd)?.ok_or(unsupported(API, User32Case::DialogSubclassed))?;
            control::send_dialog(ctx, own, WM_CHANGEUISTATE, UIS_INITIALIZE, 0, UserThen::Dialog { hwnd, step: DialogStep::UiState }.then())
        }
    }
}

/// ダイアログ `hwnd` の覚えたテンプレートを捨て、その様式が WS_VISIBLE かを返す。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<bool, End>)]
fn visible_template(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<bool, End> {
    let template = ctx.dll_mut().dialogs.remove(&hwnd).ok_or(state("ダイアログのテンプレートが無い"))?.0;
    Ok(template.style & WS_VISIBLE != 0)
}
