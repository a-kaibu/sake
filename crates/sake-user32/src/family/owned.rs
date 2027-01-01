//! ShowOwnedPopups の状態の貸し出しと知らせと、持ち主の都合の WM_SHOWWINDOW の既定の処理。規則は [`sake_user32_core::showowned`]。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::TRUE;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::{Reply, state};
use sake_save::Save;
use sake_user32_core::showowned::{Notify, Popups};
use sake_user32_core::stray::Strays;

use crate::seq::{self, Done, Send, Step, Words};
use crate::{Hwnd, User};

pub(crate) use sake_user32_core::showowned::{SW_PARENTCLOSING, SW_PARENTOPENING, ShowOwnedPopups};

/// ShowOwnedPopups の借りる状態。
pub(crate) fn popups<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Popups<'a> {
    let (thread, user) = (ctx.thread(), ctx.dll());
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    Popups { windows: &user.windows, strays, order: user.desktop.stack.front_first(), marks: &user.marks, thread }
}

impl Carry<User> for Notify {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, _: Keep<N>) -> Result<Carried<(), N>, End> {
        let lparam = if self.opening { SW_PARENTOPENING } else { SW_PARENTCLOSING };
        let words = Words { message: crate::defproc::WM_SHOWWINDOW, wparam: u32::from(self.opening), lparam };
        let steps = self.targets.into_iter().map(|target| Step::Send(Send::values(target, words))).collect();
        let thread = ctx.at().thread;
        seq::run(ctx, thread, steps, Done::Value(TRUE)).map(Carried::Later)
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("持ち主の都合の知らせの列は、ShowOwnedPopups に戻らない"))
    }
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
