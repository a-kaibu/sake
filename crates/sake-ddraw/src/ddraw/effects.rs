//! 表を変えた後の手 [`Effect`] の運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_ddraw_core::effects::Effect;
use sake_save::Save;

use super::Ddraw;
use super::refs::free;
use super::screen::present;

impl Carry<Ddraw> for Effect {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Ddraw>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        match self {
            Self::Free(freed) => free(ctx, freed)?,
            Self::Present(surface) => present(ctx, surface)?,
        }
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む DirectDraw の手に、後からの知らせが届いた"))
    }
}
