//! `GetWindowThreadProcessId` の借りる状態と、番号の尋ね。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest as Caller, Keep};
use sake_save::Save;
use sake_user32_core::stray::Strays;
use sake_user32_core::windowthread::{self, Ids, Numbers};

use crate::User;

/// `GetWindowThreadProcessId` の借りる状態。
pub(super) fn threads<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> windowthread::View<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    windowthread::View { windows: &user.windows, strays, ime: &user.ime_windows, guest: Caller::new(env, process) }
}

impl Carry<User> for Ids {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Numbers, N>, End> {
        let (process, thread) = ctx.guest_ids(self.0)?;
        Ok(Carried::Now(Numbers { process, thread }, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Numbers, End> {
        Err(state("その場で済むスレッドの番号の尋ねに、済んだ知らせが届いた"))
    }
}
