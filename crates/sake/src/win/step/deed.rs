//! 呼んだ後に DLL が読み込まれていることになる頼みの運び方。その場で済む。

use core::fmt::Debug;

use sake_advapi32_core::bcrypt::calls::LoadProvider;
use sake_save::Save;

use super::{Arrived, Carried, Carry, Keep};
use crate::end::End;
use crate::win::companions::Deed;
use crate::win::ctx::{Ctx, DllState};
use crate::win::state;

impl<D: DllState> Carry<D> for LoadProvider {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        ctx.parts().1.deeds.mark(Deed::RandomProvider);
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("読み込みの印の頼みは、その場で済む"))
    }
}
