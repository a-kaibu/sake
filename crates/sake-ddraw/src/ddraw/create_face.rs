//! 区画を作る頼み [`Make`] の運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ole32::com::Interface;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_ddraw_core::create::{Make, NewFace};
use sake_ddraw_core::create::face::Face;
use sake_ddraw_core::view::MaterialVersion;
use sake_ddraw_core::devices::DeviceFace;
use sake_ddraw_core::held::VertexBufferVersion;

use super::faces::Interfaced as _;
use sake_save::Save;

use super::Ddraw;
use super::vtables::{IDIRECT3DEXECUTEBUFFER, IDIRECT3DVERTEXBUFFER, IDIRECT3DVERTEXBUFFER7, IDIRECT3DDEVICE, IDIRECT3DDEVICE2, IDIRECT3DDEVICE3, IDIRECT3DDEVICE7, IDIRECTDRAWGAMMACONTROL, IDIRECT3DLIGHT, IDIRECT3DMATERIAL, IDIRECT3DMATERIAL3, IDIRECT3DVIEWPORT3, IDIRECTDRAWCLIPPER, IDIRECTDRAWPALETTE};

/// 装置のインターフェイスの仮想関数の表。IUnknown は Direct3D 2 の表を渡す。呼べるのは頭の三つの方法だけで、どの表の頭も同じである。
const fn device(face: DeviceFace) -> &'static Interface {
    match face {
        DeviceFace::Unknown | DeviceFace::First => &IDIRECT3DDEVICE,
        DeviceFace::Second => &IDIRECT3DDEVICE2,
        DeviceFace::Third => &IDIRECT3DDEVICE3,
    }
}

pub(super) fn interface(face: NewFace) -> &'static Interface {
    match face {
        NewFace::Of(Face::Surface { core: _, version }) | NewFace::Surface(version) => version.interface(),
        NewFace::Of(Face::Texture { core: _, version }) => version.interface(),
        NewFace::Of(Face::Material { core: _, version }) => interface(NewFace::Material(version)),
        NewFace::Of(Face::Draw { core: _, version }) | NewFace::Draw(version) => version.interface(),
        NewFace::Of(Face::Gamma { core: _ }) => &IDIRECTDRAWGAMMACONTROL,
        NewFace::Of(Face::Device { core: _, face }) | NewFace::Device(face) => device(face),
        NewFace::Device7 => &IDIRECT3DDEVICE7,
        NewFace::Of(Face::Direct3d { draw: _, version }) => version.interface(),
        NewFace::VertexBuffer(VertexBufferVersion::First) => &IDIRECT3DVERTEXBUFFER,
        NewFace::VertexBuffer(VertexBufferVersion::Seventh) => &IDIRECT3DVERTEXBUFFER7,
        NewFace::ExecuteBuffer => &IDIRECT3DEXECUTEBUFFER,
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
