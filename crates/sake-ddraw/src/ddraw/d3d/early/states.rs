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

/// IDirect3DDevice3::GetTexture。段に据えた面の IDirect3DTexture2 を参照を一つ増やして書く。据えていない段は NULL (実機: d3d6more.golden)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_texture_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, stage, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::GetTexture";
    let device = any_device7(ctx.dll(), API, this.0)?;
    let held = device.textures.iter().find(|(at, _)| *at == stage.0).map(|(_, held)| *held);
    match held {
        Some(held) => {
            let face = texture_face(ctx, API, held, TextureVersion::Second)?;
            lend(ctx, API, out.get(), face)?;
        }
        None => write_out(ctx, API, out.get(), &0u32.to_le_bytes())?,
    }
    Ok(Reply::Return(DD_OK))
}

