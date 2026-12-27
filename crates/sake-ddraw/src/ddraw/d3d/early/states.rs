//! IDirect3DDevice 1 から 3 の状態の読み書き。

use super::*;

/// IDirect3DDevice2・3::GetRenderState。0 は E_INVALIDARG、256 からは止まる。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_render_state_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, index, out): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::GetRenderState";
    let core = core_of(ctx.dll(), this.0);
    let device = any_device7(ctx.dll(), API, core)?;
    let index = usize::clamped(index.0);
    if index == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 装置の 136 からの状態は描くために光の状態から組むもので、ゲストの置いた値ではない。
    let later = &any_early(ctx.dll(), API, core)?.later;
    let given = match index.checked_sub(LATER) {
        Some(at) => later.get(at),
        None => device.states.get(index),
    };
    let value = *given.ok_or(unsupported(API, DdrawCase::OtherEarlyState))?;
    write_out(ctx, API, out.get(), &value.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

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

/// IDirect3DDevice2・3::GetStats。版 2 は D3DSTATS の大きさを書いた出力先に数を書き、他は E_INVALIDARG。版 3 は E_NOTIMPL
/// (実機: d3d6count.golden)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_stats_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice2::GetStats";
    const E_NOTIMPL: u32 = 0x8000_4001;
    let early = any_early(ctx.dll(), API, core_of(ctx.dll(), this.0))?;
    if early.edition == Edition::Third {
        return Ok(Reply::Return(E_NOTIMPL));
    }
    let counts = early.counts;
    if out.get() == 0 || read_word(ctx, API, out.get())? != STATS_BYTES {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    write_words(ctx, API, out.get(), &counts.words())?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice2・3::GetLightState。無い番号は E_INVALIDARG。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_light_state(ctx: &mut Ctx<'_, '_, Ddraw>, (this, index, out): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::GetLightState";
    let early = any_early(ctx.dll(), API, core_of(ctx.dll(), this.0))?;
    let index = usize::clamped(index.0);
    let Some(value) = early.light_states.get(index).copied().filter(|_| has_light_state(early.edition, index)) else { return Ok(Reply::Return(E_INVALIDARG)) };
    write_out(ctx, API, out.get(), &value.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice2・3::SetLightState。Direct3D 5 の COLORVERTEX は何もせず DD_OK。材料 (1) は 0 か材料の番号。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_light_state(ctx: &mut Ctx<'_, '_, Ddraw>, (this, index, value): (ComObject, ValueType, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::SetLightState";
    const MATERIAL: usize = 1;
    let core = core_of(ctx.dll(), this.0);
    let edition = any_early(ctx.dll(), API, core)?.edition;
    let index = usize::clamped(index.0);
    let known = value.0 == 0 || matches!(ctx.dll().objects.get(&value.0), Some(crate::ddraw::Object { kind: Kind::Material(_), .. }));
    if !(1..=8).contains(&index) || (index == MATERIAL && !known) {
        return Err(unsupported(API, DdrawCase::OtherEarlyState));
    }
    if has_light_state(edition, index)
        && let Some(slot) = any_early_mut(ctx.dll_mut(), API, core)?.light_states.get_mut(index)
    {
        *slot = value.0;
    }
    Ok(Reply::Return(DD_OK))
}
