//! 消えたオブジェクトを返す頼み ([`sake_d3d9_core::common::reclaim::Reclaim`]) と、Release の頼みの運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d3d9_core::common::reclaim::Reclaim;
use sake_save::Save;
use sake_d3d9_core::d3d8::release::Leaving;
use sake::win::error::WinError;

use super::D3d8;
use super::screen::{self, Change, Finish};
use crate::counts::clean;

impl Carry<D3d8> for Reclaim {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d8>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        clean(ctx, self.0)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む返す頼みに、後からの知らせが届いた"))
    }
}

impl Carry<D3d8> for Leaving {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d8>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        match self {
            Leaving::Reclaim(cleanup) => {
                clean(ctx, cleanup)?;
                Ok(Carried::Now((), keep))
            }
            Leaving::Restore { full, refs } => {
                if full.presented {
                    ctx.set_last_error(WinError::SUCCESS)?;
                }
                drop(keep);
                Ok(Carried::Later(screen::run(ctx, Change::new(Some(full), Some(screen::home(full)), None, Finish::Released { refs }))?))
            }
        }
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む返す頼みに、後からの知らせが届いた"))
    }
}
