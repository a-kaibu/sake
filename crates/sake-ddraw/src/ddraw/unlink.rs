//! 参照を手放しうる関数の頼み [`Cleanup`] の運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_ddraw_core::unlink::Cleanup;
use sake_save::Save;

use super::Ddraw;
use super::refs::free;

impl Carry<Ddraw> for Cleanup {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Ddraw>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        free(ctx, self.0)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む DirectDraw の後始末に、後からの知らせが届いた"))
    }
}
