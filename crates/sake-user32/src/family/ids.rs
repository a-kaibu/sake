//! GetParent と GetDlgCtrlID。ウィンドウの表に無い既定の IME のウィンドウは、それを持つウィンドウと番号 0 を答える。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;

use super::{id_word, listed, parent_answer};
use crate::cases::User32Case;
use crate::{Hwnd, User};

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`parent_answer`] (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL @test(sake::guests dialog::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
pub(crate) fn get_parent(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if let Some(owner) = crate::imewnd::holder(ctx, hwnd.0)? {
        return Ok(Reply::Return(owner.0));
    }
    match crate::api::window_or_fail(ctx, hwnd.0, 0)? {
        Ok(window) => Ok(Reply::Return(parent_answer(window.family, window.style))),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: メニューを持つ親の無いウィンドウなら `End`
/// - 後: 子はその番号、親の無いウィンドウは 0 (最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests dialog::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
pub(crate) fn get_dlg_ctrl_id(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    // 持ち主のあるウィンドウの番号は 0 (既定の IME のウィンドウ、guest/dlgplain.golden の after)。
    if crate::imewnd::holder(ctx, hwnd.0)?.is_some() {
        return Ok(Reply::Return(0));
    }
    let family = match crate::api::window_or_fail(ctx, hwnd.0, 0)? {
        Ok(window) => window.family,
        Err(reply) => return Ok(reply),
    };
    if listed(family) && ctx.dll().bars.has(hwnd) {
        return Err(unsupported("GetDlgCtrlID", User32Case::TopLevelMenuAsId));
    }
    Ok(Reply::Return(id_word(family)))
}
