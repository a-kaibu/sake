//! IDirect3DDevice 1 から 3 の状態の読み書き。

use super::*;

/// IDirect3DDevice2・3::SetRenderState。0 は E_INVALIDARG。256 からと、テクスチャでない TEXTUREHANDLE は止まる。Direct3D 6 は 0 の TEXTUREHANDLE だけ受ける。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_render_state_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, index, value): (ComObject, ValueType, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::SetRenderState";
    const TEXTUREHANDLE: usize = 1;
    let core = core_of(ctx.dll(), this.0);
    let index = usize::clamped(index.0);
    let bound = value.0 == 0 || (any_early(ctx.dll(), API, core)?.edition != Edition::Third && surface(ctx.dll(), API, ctx.dll().handles.core_of(value.0)).is_ok());
    if index == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if index == TEXTUREHANDLE && !bound {
        return Err(unsupported(API, DdrawCase::OtherEarlyState));
    }
    let slot = match index.checked_sub(LATER) {
        Some(at) => any_early_mut(ctx.dll_mut(), API, core)?.later.get_mut(at),
        None => any_device7_mut(ctx.dll_mut(), API, core)?.states.get_mut(index),
    };
    let old = std::mem::replace(slot.ok_or(unsupported(API, DdrawCase::OtherEarlyState))?, value.0);
    if old != value.0 {
        any_early_mut(ctx.dll_mut(), API, core)?.texels.follow(index, value.0);
    }
    Ok(Reply::Return(DD_OK))
}

