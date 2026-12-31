//! 面の列挙の頼みの運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_raster::geom::Size;
use sake_save::Save;
use sake_winapi::invoke::Invoke;
use sake_ddraw_core::search::{Told, WalkAsk};

use super::create_face::interface;
use super::Ddraw;

impl Carry<Ddraw> for WalkAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Ddraw>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        Ok(match self {
            Self::Screen => {
                let (width, height) = super::needs::screen_size(ctx);
                Carried::Now(Told::Screen(Size { width, height }), keep)
            }
            Self::Face(face) => Carried::Now(Told::Face(ctx.com_object(interface(face))?), keep),
            Self::Call(invoke) => match Carry::<Ddraw>::carry(invoke, ctx, keep)? {
                Carried::Later(reply) => Carried::Later(reply),
                Carried::Now(returned, keep) => Carried::Now(Told::Returned(returned.value), keep),
            },
        })
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        Ok(Told::Returned(<Invoke as Carry<Ddraw>>::received(arrived)?.value))
    }
}
