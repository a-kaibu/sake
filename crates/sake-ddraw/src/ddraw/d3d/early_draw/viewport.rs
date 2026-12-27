//! ビューポートの Clear。

use super::*;

/// 消去するビューポートの行き先。
pub(in crate::ddraw) enum Aim {
    /// 装置の番地と、背景の色。
    At { device: u32, color: u32 },
    /// 消去できない時の答え。
    Refused(u32),
}

/// 消去するビューポート `this` の装置に、視野を写す。装置に付いていなければ D3DERR_VIEWPORTHASNODEVICE、視野が決まっていなければ
/// D3DERR_VIEWPORTDATANOTSET (guest/d3d6odd.golden の clear lone と clear unset)。
pub(in crate::ddraw) fn aimed(ddraw: &mut Ddraw, api: &'static str, this: u32) -> Result<Aim, End> {
    let Some(Kind::Viewport(view)) = ddraw.objects.get(&this).map(|object| &object.kind) else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    let Some(at) = view.device else { return Ok(Aim::Refused(D3DERR_VIEWPORTHASNODEVICE)) };
    let Some(window) = view.window else { return Ok(Aim::Refused(D3DERR_VIEWPORTDATANOTSET)) };
    let color = match view.background.and_then(|handle| ddraw.objects.get(&handle)).map(|object| &object.kind) {
        Some(Kind::Material(material)) => material_fill(&material.words),
        Some(_) | None => 0,
    };
    let [x, y, width, height] = window.area;
    any_device7_mut(ddraw, api, at)?.viewport = [x, y, width, height, 0, 0x3f80_0000];
    Ok(Aim::At { device: at, color })
}

/// IDirect3DViewport3::Clear。描画先は背景の材料の拡散の色 (無ければ黒) で、深度は 1 で塗る。深度の面が無ければ、深度の旗は無いのと同じ
/// (guest/d3d6draw.golden の clear)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, DataLength, Va, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn clear_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, count, rects, flags): (ComObject, DataLength, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::Clear";
    let (device, color) = match aimed(ctx.dll_mut(), API, this.0)? {
        Aim::At { device, color } => (device, color),
        Aim::Refused(answer) => return Ok(Reply::Return(answer)),
    };
    // 描画先も深度も指さない旗は E_INVALIDARG (guest/d3d6odd.golden の clear)。
    if flags.0.trailing_zeros() >= 2 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if flags.0 > 3 {
        return Err(unsupported(API, DdrawCase::OtherClearFlags));
    }
    let target = any_device7(ctx.dll(), API, device)?.surface;
    let zbuffer = surface(ctx.dll(), API, target)?.zbuf();
    let flags = clearable(flags.0, zbuffer.is_some());
    if count.0 == 0 || flags == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    // 背景の深度面があれば、深度は 1 でなく背景の深度面で塗る。
    let backdrop = viewport(ctx.dll(), API, this.0)?.depth.filter(|_| flags & 2 != 0);
    if backdrop.is_some_and(|backdrop| !backdrop.readable(ctx.dll())) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let answer = clear(ctx, (ComObject(device), count, rects, Flags(flags), Color(color), SingleBits(0x3f80_0000), Number(0)))?;
    if let (Some(backdrop), Some(zbuffer)) = (backdrop, zbuffer) {
        let view = viewport_of(any_device7(ctx.dll(), API, device)?.viewport);
        let areas = cleared_areas(ctx, API, (count, rects), view)?;
        paint(ctx, API, (backdrop.face, zbuffer), view, &areas)?;
    }
    Ok(answer)
}

/// IDirect3DViewport3::Clear2。深度の面が無いのに深度の旗があれば D3DERR_ZBUFFER_NOTPRESENT で、描画先も塗らない。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, DataLength, Va, Flags, Color, SingleBits, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn clear2_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, count, rects, flags, color, z, stencil): (ComObject, DataLength, Va, Flags, Color, SingleBits, Number)) -> Result<Reply, End> {
    let device = match aimed(ctx.dll_mut(), "IDirect3DViewport3::Clear2", this.0)? {
        Aim::At { device, .. } => device,
        Aim::Refused(answer) => return Ok(Reply::Return(answer)),
    };
    if count.0 == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    // 背景の深度面を据えたビューポートの深度の Clear2 は E_INVALIDARG (guest/d3d6part.golden の clear2)。
    if flags.0 & 2 != 0 && viewport(ctx.dll(), "IDirect3DViewport3::Clear2", this.0)?.depth.is_some() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let target = any_device7(ctx.dll(), "IDirect3DViewport3::Clear2", device)?.surface;
    // 深度の面の無い描画先へのステンシルは Z バッファが無いと答え、描画先と一緒の知らない旗 8 は無視する (guest/d3d6odd.golden の clear2)。
    if flags.0 == 4 && surface(ctx.dll(), "IDirect3DViewport3::Clear2", target)?.zbuf().is_none() {
        return Ok(Reply::Return(D3DERR_ZBUFFER_NOTPRESENT));
    }
    let flags = if flags.0 == 9 { Flags(1) } else { flags };
    clear(ctx, (ComObject(device), count, rects, flags, color, z, stencil))
}
