//! クリッパ・背景の深度面・DC からの面の頼みの運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_ddraw_core::hosted::{Heard, Host};
use sake_save::Save;

use super::create_face::interface;
use super::Ddraw;

impl Carry<Ddraw> for Host {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Ddraw>, keep: Keep<N>) -> Result<Carried<Heard, N>, End> {
        let heard = match self {
            Self::IsWindow(hwnd) => Heard::Window(super::needs::window_of(ctx, Hwnd(hwnd)).is_some()),
            Self::ScreenDc => Heard::Dc(super::needs::screen_dc(ctx)?.0),
            Self::Object(face) => Heard::Object(ctx.com_object(interface(face))?),
            Self::Free(freed) => {
                super::refs::free(ctx, freed)?;
                Heard::Freed
            }
        };
        Ok(Carried::Now(heard, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Heard, End> {
        Err(state("その場で済む頼みに、後からの知らせが届いた"))
    }
}
