//! ビューポートの光源。

use super::*;

/// IDirect3DViewport3::AddLight。既にどれかのビューポートに付いていれば D3DERR_LIGHTHASVIEWPORT。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn add_light(ctx: &mut Ctx<'_, '_, Ddraw>, (this, lamp): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::AddLight";
    viewport(ctx.dll(), API, this.0)?;
    let light = crate::ddraw::d3d::matter::light_mut(ctx.dll_mut(), API, lamp.0)?;
    if light.viewport.is_some() {
        return Ok(Reply::Return(D3DERR_LIGHTHASVIEWPORT));
    }
    light.viewport = Some(this.0);
    retain(ctx, API, lamp.0)?;
    viewport_mut(ctx.dll_mut(), API, this.0)?.lights.push(lamp.0);
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DViewport3::DeleteLight。このビューポートの光でなければ D3DERR_LIGHTNOTINTHISVIEWPORT。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn delete_light(ctx: &mut Ctx<'_, '_, Ddraw>, (this, lamp): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::DeleteLight";
    let view = viewport_mut(ctx.dll_mut(), API, this.0)?;
    if !view.lights.contains(&lamp.0) {
        return Ok(Reply::Return(D3DERR_LIGHTNOTINTHISVIEWPORT));
    }
    view.lights.retain(|at| *at != lamp.0);
    crate::ddraw::d3d::matter::light_mut(ctx.dll_mut(), API, lamp.0)?.viewport = None;
    drop_ref(ctx, lamp.0)?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DViewport3::NextLight。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Va, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn next_light(ctx: &mut Ctx<'_, '_, Ddraw>, (this, from, out, flag): (ComObject, ComObject, Va, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::NextLight";
    let found = walked(&viewport(ctx.dll(), API, this.0)?.lights, Walk { from: from.0, flag: flag.0 });
    hand(ctx, API, found, out)
}

/// IDirect3DViewport3::QueryInterface と IDirect3DLight::QueryInterface。自分のインターフェイスだけを渡し、他は NULL を書いて
/// E_NOINTERFACE。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn query_interface_part(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::QueryInterface";
    let object = kind(ctx.dll(), API, this.0)?;
    let part = if matches!(object, Kind::Viewport(_)) {
        Part::Viewport
    } else if matches!(object, Kind::Light(_)) {
        Part::Light
    } else if matches!(object, Kind::ExecuteBuffer(_)) {
        Part::ExecuteBuffer
    } else {
        return Err(unsupported(API, DdrawCase::OtherDirectDrawKind));
    };
    if !part.answers(&read_iid(ctx, API, iid.get())?) {
        return refuse(ctx, API, out.get(), E_NOINTERFACE);
    }
    lend(ctx, API, out.get(), this.0)?;
    Ok(Reply::Return(DD_OK))
}
