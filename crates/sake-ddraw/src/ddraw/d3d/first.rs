//! IDirect3D の最初の版の材料・テクスチャ・装置の、状態をほとんど持たない方法 (guest/d3d1old.golden)。

use sake::end::End;
use sake::win::args::{ComObject, Number};
use sake::win::ctx::Ctx;
use sake::win::Reply;
use sake_ddraw_core::handles::Swap;

use super::early::any_early;
use crate::ddraw::Ddraw;
use crate::ddraw::api::{DD_OK, E_NOTIMPL, surface};
use crate::ddraw::refs::core_of;

/// IDirect3DMaterial::Reserve と Unreserve。E_NOTIMPL を返す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::ddraw) const fn reserve_material(_: &mut Ctx<'_, '_, Ddraw>, (_,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(E_NOTIMPL))
}

/// IDirect3DTexture::Unload。面はそのままで DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn unload_texture(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    surface(ctx.dll(), "IDirect3DTexture::Unload", core_of(ctx.dll(), this.0))?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DTexture::PaletteChanged。面の色は描くたびに読むので DD_OK だけを返す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Number, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn palette_changed(ctx: &mut Ctx<'_, '_, Ddraw>, (this, _, _): (ComObject, Number, Number)) -> Result<Reply, End> {
    surface(ctx.dll(), "IDirect3DTexture::PaletteChanged", core_of(ctx.dll(), this.0))?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice・2::SwapTextureHandles。二つのテクスチャのハンドルを入れ替える。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn swap_texture_handles(ctx: &mut Ctx<'_, '_, Ddraw>, (this, first, second): (ComObject, ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice::SwapTextureHandles";
    any_early(ctx.dll(), API, core_of(ctx.dll(), this.0))?;
    let swap = Swap { first: core_of(ctx.dll(), first.0), second: core_of(ctx.dll(), second.0) };
    for core in [swap.first, swap.second] {
        surface(ctx.dll(), API, core)?;
    }
    ctx.dll_mut().handles.swap(swap);
    Ok(Reply::Return(DD_OK))
}
