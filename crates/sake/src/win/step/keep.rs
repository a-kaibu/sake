//! 最後のエラーの番号を書く頼み ([`KeepError`]) と読む頼み ([`LastError`]) の運び方。どちらもその場で済む。

use core::fmt::Debug;

use sake_save::Save;
use sake_winapi::step::{KeepError, LastError};

use super::{Arrived, Carried, Carry, Keep};
use crate::end::End;
use crate::win::ctx::{Ctx, DllState};
use crate::win::state;

impl<D: DllState> Carry<D> for KeepError {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let thread = ctx.thread();
        let (win, env) = ctx.whole();
        win.keep_guest_error(env, thread, self.0)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済むエラーの番号の頼みに、後からの知らせが届いた"))
    }
}

impl<D: DllState> Carry<D> for LastError {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let thread = ctx.thread();
        let (win, env) = ctx.whole();
        Ok(Carried::Now(win.last_error(env, thread)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済むエラーの番号の頼みに、後からの知らせが届いた"))
    }
}
