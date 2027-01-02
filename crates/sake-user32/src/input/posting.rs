//! ShowWindowAsync の状態の貸し出しと投函。規則は [`sake_user32_core::showasync`]。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_user32_core::showasync::{Post, Posting};
use sake_user32_core::stray::Strays;

use crate::User;
use crate::seq::Step;

/// ShowWindowAsync の借りる状態。
pub(crate) fn posting<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Posting<'a> {
    let user = ctx.dll();
    Posting { windows: &user.windows, strays: Strays { combo: &user.inherited, ime: &user.ime_windows } }
}

impl Carry<User> for Post {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let (user, _, env) = ctx.parts();
        crate::msg::ensure_queue(user, env, self.thread)?;
        let queue = crate::msg::queue(user, self.thread)?;
        queue.show_asked();
        let wake = queue.wake;
        user.shows.entry(self.thread).or_default().push(Step::ShowAsync { hwnd: self.hwnd, command: self.command });
        crate::msg::signal_from(env, self.thread, wake)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("表示の指定の投函は、後から届かない"))
    }
}
