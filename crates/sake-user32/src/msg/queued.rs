//! 列の関数 ([`sake_user32_core::queued`]・[`sake_user32_core::posting`]) の頼みの運び方と、借りる状態。

use sake_user32_core::translating::Translating;
use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake_user32_core::posting::Postal;
use sake_user32_core::queued::{QueueAsk, Queuing};
use sake_user32_core::stray::Strays;

use crate::User;
use super::{ensure_queue_in, signal_from};
use crate::seq::Step;

impl Carry<User> for QueueAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        match self {
            Self::Open(thread) => ensure_queue_in(ctx, thread)?,
            Self::Wake(thread, wake) => {
                let (_, _, env) = ctx.parts();
                signal_from(env, thread, wake)?;
            }
            Self::Overdue => {
                let (user, _, env) = ctx.parts();
                crate::input::late::overdue(user, env)?;
            }
        }
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む列の頼みに、済んだ知らせが届いた"))
    }
}

/// 列の関数の借りる状態。
pub(crate) fn queuing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Queuing<'a, Step> {
    let (thread, now, process) = (ctx.thread(), ctx.now(), ctx.process());
    let (user, _, _, env) = ctx.layers();
    Queuing { queues: &mut user.queues, thread, now, guest: Guest::new(env, process) }
}

/// 投函の関数の借りる状態。
pub(crate) fn postal<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Postal<'a, Step> {
    let (thread, now) = (ctx.thread(), ctx.now());
    let (user, _, core, _) = ctx.layers();
    let code_page = core.code_page;
    let cursor = user.desktop.cursor;
    let User { queues, windows, inherited, ime_windows, .. } = user;
    Postal { queues, windows, strays: Strays { combo: inherited, ime: ime_windows }, ids: core, thread, code_page, now, cursor }
}

/// TranslateMessage の借りる状態。
pub(crate) fn translating<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Translating<'a, Step> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (user, _, _, env) = ctx.layers();
    Translating { queues: &mut user.queues, thread, guest: Guest::new(env, process) }
}
