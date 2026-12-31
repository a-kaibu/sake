//! 面を作る関数の頼みの運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::guest::PageLen;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_ddraw_core::making::{Build, Built};
use sake_ddraw_core::planes::Backing;
use sake_raster::geom::Size;
use sake_save::Save;

use super::create_face::interface;
use super::Ddraw;
use crate::ddraw::cases::DdrawCase;

const API: &str = "IDirectDraw7::CreateSurface";

impl Carry<Ddraw> for Build {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Ddraw>, keep: Keep<N>) -> Result<Carried<Built, N>, End> {
        let built = match self {
            Self::Screen => {
                let (width, height) = super::needs::screen_size(ctx);
                Built::Screen(Size { width, height })
            }
            Self::Free(freed) => {
                super::refs::free(ctx, freed)?;
                Built::Freed
            }
            Self::Pages(bytes) => {
                let reserved = PageLen::covering(bytes).ok_or(unsupported(API, DdrawCase::SurfaceTooLarge))?;
                let base = super::needs::allocate_pixels(ctx, reserved)?;
                Built::Pages(Backing { pixels: base.get(), reserved: reserved.get() })
            }
            Self::Object(face) => Built::Object(ctx.com_object(interface(face))?),
        };
        Ok(Carried::Now(built, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Built, End> {
        Err(state("その場で済む面作りの手に、後からの知らせが届いた"))
    }
}
