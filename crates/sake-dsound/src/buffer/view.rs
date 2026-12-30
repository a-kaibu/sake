//! 純粋な形の方法が借りる状態と、その頼みの果たし方。

use sake_dsound_core::buffer::Buffers;
use sake_dsound_core::buffer::controls::Advance;
use sake_save::Save;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};

use super::super::{Dsound, playback};

/// バッファの方法の借りる状態。
pub(crate) fn buffers<'a>(ctx: &'a mut Ctx<'_, '_, Dsound>) -> Buffers<'a> {
    let process = ctx.process();
    let (dsound, _, env) = ctx.parts();
    let now = env.kernel.now();
    Buffers { guest: Guest::new(env, process), objects: &mut dsound.objects, now }
}

impl Carry<Dsound> for Advance {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dsound>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        playback::advance(ctx, self.0)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("音の出力はその場で進める"))
    }
}
