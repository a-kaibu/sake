//! 消えたオブジェクトを返す頼み ([`sake_d3d9_core::common::reclaim::Reclaim`]) の運び方。その場で済む。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d3d9_core::common::reclaim::Reclaim;
use sake_save::Save;

use super::D3d8;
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
