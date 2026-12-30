//! 区画を作る頼み [`Make`] の運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ole32::com::Interface;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_ddraw_core::create::{Make, NewFace};
use sake_ddraw_core::view::MaterialVersion;
use sake_save::Save;

use super::Ddraw;
use super::vtables::{IDIRECT3DLIGHT, IDIRECT3DMATERIAL, IDIRECT3DMATERIAL3, IDIRECT3DVIEWPORT3, IDIRECTDRAWCLIPPER, IDIRECTDRAWPALETTE};

const fn interface(face: NewFace) -> &'static Interface {
    match face {
        NewFace::Viewport => &IDIRECT3DVIEWPORT3,
        NewFace::Material(MaterialVersion::First) => &IDIRECT3DMATERIAL,
        NewFace::Material(MaterialVersion::Second | MaterialVersion::Third) => &IDIRECT3DMATERIAL3,
        NewFace::Light => &IDIRECT3DLIGHT,
        NewFace::Clipper => &IDIRECTDRAWCLIPPER,
        NewFace::Palette => &IDIRECTDRAWPALETTE,
    }
}

impl Carry<Ddraw> for Make {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Ddraw>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(ctx.com_object(interface(self.0))?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済む DirectDraw の区画作りに、後からの知らせが届いた"))
    }
}
