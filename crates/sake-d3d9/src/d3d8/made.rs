//! 段の面とバッファを作る頼みの運び方。どれもその場で済む。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d3d9_core::d3d8::buffer::Buffer;
use sake_d3d9_core::d3d8::create::{Asked, NewBuffer};
use sake_d3d9_core::d3d8::surfaces::NewFace;
use sake_save::Save;

use super::D3d8;
use super::object::{Kind, Level, new_object};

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

impl Carry<D3d8> for NewBuffer {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d8>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let NewBuffer { owner, asked: Asked { usage, pool, length, form }, indices } = self;
        let base = ctx.surface_memory(length)?;
        let buffer = Buffer { usage, pool, length, form, base };
        let made = new_object(ctx, 1, Some(owner), if indices { Kind::Indices(buffer) } else { Kind::Vertices(buffer) })?;
        Ok(Carried::Now(made, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済むバッファの頼みに、後からの知らせが届いた"))
    }
}
