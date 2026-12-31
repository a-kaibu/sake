//! IUnknown の方法の頼みを果たす。

use sake::end::End;
use sake::host::{Output, Sound};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_quartz_core::com::Lifecycle;
use sake_save::Save;

use super::{Quartz, graph};

/// 頼み `ask` を果たして答えを返す。
fn perform(ctx: &mut Ctx<'_, '_, Quartz>, ask: Lifecycle) -> Result<u32, End> {
    match ask {
        Lifecycle::New(face) => ctx.com_object(graph::interface(face)),
        Lifecycle::Signal(wake) => {
            ctx.raise_signal(wake)?;
            Ok(0)
        }
        Lifecycle::DropLamp(lamp) => {
            let process = ctx.core().process;
            ctx.env().kernel.drop_timer(lamp.timer)?;
            ctx.env().kernel.release_object(process, lamp.object)?;
            Ok(0)
        }
        Lifecycle::CloseSound(stream) => {
            ctx.env().outputs.push(Output::Sound(Sound::Close { stream }));
            Ok(0)
        }
        Lifecycle::FreeObject(addr) => {
            ctx.free_com_object(addr)?;
            Ok(0)
        }
    }
}

impl Carry<Quartz> for Lifecycle {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Quartz>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(perform(ctx, self)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(sake::win::state("quartz の IUnknown の頼みは待たない"))
    }
}
