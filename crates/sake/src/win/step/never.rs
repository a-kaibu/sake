//! 何も頼まない関数の頼み ([`core::convert::Infallible`]) の運び方。

use core::fmt::Debug;

use sake_save::Save;

use super::{Arrived, Carried, Carry, Keep};
use crate::end::End;
use crate::win::ctx::{Ctx, DllState};

impl<D: DllState> Carry<D> for core::convert::Infallible {
    fn carry<N: Save + Clone + Debug + 'static>(self, _: &mut Ctx<'_, '_, D>, _: Keep<N>) -> Result<Carried<Self::Reply, N>, End> {
        match self {}
    }

    fn received(_: Arrived<'_>) -> Result<Self::Reply, End> {
        Err(crate::win::state("何も頼まない関数に答えが届いた"))
    }
}
