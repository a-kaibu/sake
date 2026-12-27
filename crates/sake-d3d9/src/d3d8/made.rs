//! 段の面と、装置の資源を作る頼みの運び方。どれもその場で済む。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d3d9_core::d3d8::buffer::Buffer;
use sake_d3d9_core::d3d8::create::buffers::Asked;
use sake_d3d9_core::d3d8::create::{Made, NewResource, Storage};
use sake_d3d9_core::d3d8::surfaces::NewFace;
use sake_save::Save;

use super::D3d8;
use super::image::Image;
use super::object::{Kind, Level, new_object};
use super::surface::guest_image;
use super::texture::make_texture;

impl Carry<D3d8> for NewFace {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d8>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let NewFace { texture, index, volume } = self;
        let level = Level { texture, index };
        let made = new_object(ctx, 0, None, if volume { Kind::Volume(level) } else { Kind::Level(level) })?;
        ctx.dll_mut().texture_mut("IDirect3DTexture8::GetSurfaceLevel", texture)?.handed.insert(index, made);
        Ok(Carried::Now(made, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済む段の面の頼みに、後からの知らせが届いた"))
    }
}

impl Carry<D3d8> for NewResource {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d8>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let NewResource { owner, made } = self;
        let kind = match made {
            Made::Buffer(Asked { usage, pool, length, form, indices }) => {
                let base = ctx.surface_memory(length)?;
                let buffer = Buffer { usage, pool, length, form, base };
                if indices { Kind::Indices(buffer) } else { Kind::Vertices(buffer) }
            }
            Made::Surface { shape, storage } => Kind::Surface(match storage {
                Storage::Guest => guest_image(ctx, shape)?,
                Storage::Hosted => Image::hosted(shape)?,
                Storage::Depth => Image::buried(shape)?,
            }),
            Made::Texture { form, levels } => Kind::Texture(make_texture(ctx, form, levels)?),
        };
        let object = new_object(ctx, 1, Some(owner), kind)?;
        Ok(Carried::Now(object, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済む作る頼みに、後からの知らせが届いた"))
    }
}
