//! 口から外れた物を手放す頼み ([`Dropping`]) の運び方。その場で済む。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d3d11_core::object::binding::Dropping;
use sake_d3d11_core::object::unknown::Releasing;
use sake_save::Save;

use super::Dxgi;
use super::object::{let_go, release};

impl Carry<Dxgi> for Dropping {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dxgi>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        self.0.into_iter().try_for_each(|id| let_go(ctx, id))?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("手放す頼みは後から届かない"))
    }
}

impl Carry<Dxgi> for Releasing {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dxgi>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let left = release(ctx, self.0)?;
        Ok(Carried::Now(left, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("手放す頼みは後から届かない"))
    }
}
