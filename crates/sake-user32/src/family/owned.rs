//! ShowOwnedPopups と、持ち主の都合の WM_SHOWWINDOW の既定の処理 (Windows 実機 guest/showowned.golden)。
//!
//! ShowOwnedPopups は、持たれるウィンドウへ前から順に WM_SHOWWINDOW (lParam は SW_PARENTCLOSING か SW_PARENTOPENING) を送る。
//! 隠すときは見えるものへ、見せるときは持ち主の都合で隠したものへ送る。隠すか見せるのは DefWindowProc。

use sake::end::End;
use sake::win::api::TRUE;
use sake::win::ctx::Ctx;
use sake::win::Reply;

use sake::win::args::Bool32;
use crate::seq::{self, Done, Send, Step, Words};
use crate::{Hwnd, User};

/// WM_SHOWWINDOW の lParam。
pub(crate) const SW_PARENTCLOSING: u32 = 1;
/// WM_SHOWWINDOW の lParam。
pub(crate) const SW_PARENTOPENING: u32 = 3;

/// `ShowOwnedPopups(hwnd, show)`。
///
/// # 契約
/// - 後: 無いウィンドウなら ERROR_INVALID_WINDOW_HANDLE で FALSE。他は上の順で送って TRUE @test(sake::guests showowned::the_default_host_matches_windows)
pub(crate) fn show_owned_popups(ctx: &mut Ctx<'_, '_, User>, (hwnd, show): (Hwnd, Bool32)) -> Result<Reply, End> {
    const API: &str = "ShowOwnedPopups";
    if let Err(reply) = crate::api::own_window_or_fail(ctx, API, hwnd.0)? {
        return Ok(reply);
    }
    let user = ctx.dll();
    let owner = |at: Hwnd| user.window(at.0).and_then(|window| crate::family::owner(window.family));
    let opening = show.0 != 0;
    let mut steps = Vec::new();
    for target in sake_user32_core::fronting::owned_by(user.desktop.stack.front_first(), hwnd, owner) {
        let due = if opening { user.marks.hidden_by_owner(target) } else { user.window(target.0).is_some_and(crate::Window::visible) };
        if due {
            let lparam = if opening { SW_PARENTOPENING } else { SW_PARENTCLOSING };
            steps.push(Step::Send(Send::values(target, Words { message: crate::defproc::WM_SHOWWINDOW, wparam: u32::from(opening), lparam })));
        }
    }
    if steps.is_empty() {
        return Ok(Reply::Return(TRUE));
    }
    let thread = ctx.at().thread;
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// DefWindowProc の、lParam が持ち主の都合の WM_SHOWWINDOW。
///
/// # 契約
/// - 後: 閉じるときは見えていれば隠して印を付け、開くときは印があれば外して活性にせず見せる。他は何もせず 0 @test(sake::guests showowned::the_default_host_matches_windows)
pub(crate) fn parent_shown(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, opening: bool) -> Result<Reply, End> {
    let visible = ctx.dll().window(hwnd.0).is_some_and(crate::Window::visible);
    let marked = ctx.dll().marks.hidden_by_owner(hwnd);
    if opening && marked && !visible {
        ctx.dll_mut().marks.set_hidden_by_owner(hwnd, false);
        return crate::input::quiet::for_owner(ctx, hwnd, true);
    }
    if !opening && visible {
        ctx.dll_mut().marks.set_hidden_by_owner(hwnd, true);
        return crate::input::quiet::for_owner(ctx, hwnd, false);
    }
    Ok(Reply::Return(0))
}
