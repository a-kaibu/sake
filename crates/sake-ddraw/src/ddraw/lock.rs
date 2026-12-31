//! GetDC と ReleaseDC の頼み [`DcAsk`] の運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_ddraw_core::lock::dc::{DcAsk, DcTold};
use sake_save::Save;

use super::Ddraw;
use super::needs::{drop_surface_dc, surface_dc};
use super::screen::present;

impl Carry<Ddraw> for DcAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Ddraw>, keep: Keep<N>) -> Result<Carried<DcTold, N>, End> {
        let told = match self {
            Self::Lend(dib) => DcTold::Lent(surface_dc(ctx, *dib)?),
            Self::Return(lent) => {
                drop_surface_dc(ctx, &lent);
                DcTold::Done
            }
            Self::Present(surface) => {
                present(ctx, surface)?;
                DcTold::Done
            }
        };
        Ok(Carried::Now(told, keep))
    }

    fn received(_: Arrived<'_>) -> Result<DcTold, End> {
        Err(state("その場で済む DC の手に、後からの知らせが届いた"))
    }
}
