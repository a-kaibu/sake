//! WIC の絵の源から作るビットマップ (CreateBitmapFromWicBitmap) の頼みの運び方。処理は `sake_d2d1_core::wic::making` にある。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d2d1_core::wic::making::{Sourced, Sourcing};
use sake_save::Save;
use sake_winapi::invoke::Invoke;

use super::D2d1;

impl Carry<D2d1> for Sourcing {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<Sourced, N>, End> {
        match self {
            Sourcing::Call(invoke) => Ok(match invoke.carry(ctx, keep)? {
                Carried::Now(returned, keep) => Carried::Now(Sourced::Returned(returned), keep),
                Carried::Later(reply) => Carried::Later(reply),
            }),
            Sourcing::Allocate(size) => Ok(Carried::Now(Sourced::Block(ctx.heap_alloc_zeroed(size)?), keep)),
            Sourcing::Free(block) => {
                ctx.heap_return(block, "WIC の写し先")?;
                Ok(Carried::Now(Sourced::Freed, keep))
            }
            Sourcing::Keep(keeping) => Ok(match keeping.carry(ctx, keep)? {
                Carried::Now(address, keep) => Carried::Now(Sourced::Kept(address), keep),
                Carried::Later(reply) => Carried::Later(reply),
            }),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Sourced, End> {
        Ok(Sourced::Returned(<Invoke as Carry<D2d1>>::received(arrived)?))
    }
}
