//! IUnknown の方法の頼みの果たし方。

use sake_dsound_core::com::{Face, Lifecycle};
use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};

use super::{Dsound, playback, vtables};

/// 頼みを果たす。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, Lifecycle) -> Result<u32, End>)]
fn perform(ctx: &mut Ctx<'_, '_, Dsound>, asked: Lifecycle) -> Result<u32, End> {
    match asked {
        Lifecycle::New(face) => ctx.com_object(match face {
            Face::DeviceUnknown => &vtables::IDIRECTSOUND_UNKNOWN,
            Face::BufferUnknown => &vtables::IDIRECTSOUNDBUFFER_UNKNOWN,
            Face::Notify => &vtables::IDIRECTSOUNDNOTIFY,
            Face::NotifyUnknown => &vtables::IDIRECTSOUNDNOTIFY_UNKNOWN,
        }),
        Lifecycle::Advance(target) => playback::advance(ctx, target).map(|()| 0),
        Lifecycle::Close(target) => {
            let (buffer, env) = playback::lent(ctx, target)?;
            playback::close(buffer, env, target);
            Ok(0)
        }
        Lifecycle::Signal(wake) => ctx.raise_signal(wake).map(|()| 0),
        Lifecycle::FreePages(base) => ctx.free_pages(Va::new(base)).map(|()| 0),
        Lifecycle::FreeObject(address) => ctx.free_com_object(address).map(|()| 0),
    }
}

impl Carry<Dsound> for Lifecycle {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dsound>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(perform(ctx, self)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("オブジェクトの生き死にはその場で進める"))
    }
}
