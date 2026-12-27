//! IUnknown の頼む面を作る。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake_windowscodecs_core::object::calls::{NewFace, State};

use super::*;

/// 表の行が借りる状態。
pub(crate) fn counting<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    State { objects: &mut windowscodecs.objects, guest: Guest::new(env, process) }
}

impl Carry<Windowscodecs> for NewFace {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(shown(ctx, self.this.0, self.face)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("面を作る頼みは後から届かない"))
    }
}
