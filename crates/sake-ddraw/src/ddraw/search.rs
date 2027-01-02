//! 面と表示モードの列挙の頼みの運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::Reply;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_raster::geom::Size;
use sake_save::Save;
use sake_winapi::invoke::Invoke;
use sake_ddraw_core::search::{ModeCall, Told, WalkAsk};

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

impl Carry<Ddraw> for ModeCall {
    fn carry<N: Save + Clone + Debug + 'static>(self, _: &mut Ctx<'_, '_, Ddraw>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let (far, near) = self.cleared;
        let args = vec![Arg::Frame(self.frame), Arg::Cleared { far, near }, Arg::Block(self.desc), Arg::Value(self.context)];
        Ok(Carried::Later(Reply::Call(Callback { target: self.target, args: args.into(), then: keep.then() })))
    }

    fn received(arrived: Arrived<'_>) -> Result<(), End> {
        <Invoke as Carry<Ddraw>>::received(arrived).map(|_| ())
    }
}
