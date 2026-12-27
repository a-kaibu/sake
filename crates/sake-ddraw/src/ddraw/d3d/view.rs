//! IDirect3DViewport・2・3: 描く範囲と、切り取る箱と、背景と、照らす光。

use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::guest::Va;
use sake::win::args::{ComObject, Number};
use sake::win::ctx::Ctx;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake_ddraw_core::devices::Edition;
use sake_ddraw_core::view::{Part, Walk, Window, fits, walked};
use sake_raster::geom::Size;
use sake_save::Save;

use super::backdrop::Backdrop;
use super::early::{any_early, any_early_mut, give, root_owner};
use super::{E_INVALIDARG, E_NOINTERFACE, any_device7};
use crate::ddraw::Ddraw;
use crate::ddraw::ask::{read_iid, refuse};
use crate::ddraw::api::{DD_OK, kind, kind_mut, read_word, read_words, surface, write_out, write_words};
use crate::ddraw::cases::DdrawCase;
use crate::ddraw::refs::{core_of, drop_ref, lend, retain};
use crate::ddraw::vtables::IDIRECT3DVIEWPORT3;
use crate::ddraw::{Kind, Owner};

/// 視野を決めていないビューポート。
const D3DERR_VIEWPORTDATANOTSET: u32 = 0x8876_0305;
/// 装置に付けていないビューポート。
const D3DERR_VIEWPORTHASNODEVICE: u32 = 0x8876_0306;
/// 選んだビューポートの無い装置。
const D3DERR_NOCURRENTVIEWPORT: u32 = 0x8876_0307;
/// 既にビューポートを照らす光。
const D3DERR_LIGHTHASVIEWPORT: u32 = 0x8876_02EF;
/// ビューポートの光でない。
const D3DERR_LIGHTNOTINTHISVIEWPORT: u32 = 0x8876_02F0;
/// D3DVIEWPORT と D3DVIEWPORT2 の大きさ。
const SIZE: u32 = 44;

/// ビューポートの状態。
#[derive(Debug, Save)]
pub(crate) struct Viewport {
    /// 作った DirectDraw。
    #[save(1)]
    pub(crate) owner: Owner,
    /// 付いている装置。
    #[save(2)]
    pub(crate) device: Option<u32>,
    /// 視野。決めるまでは無い。
    #[save(3)]
    pub(crate) window: Option<Window>,
    /// 背景の材料の番号。
    #[save(4)]
    pub(crate) background: Option<u32>,
    /// 照らす光 (付けた順)。参照を一つずつ持つ。
    #[save(5)]
    pub(crate) lights: Vec<u32>,
    /// 背景の深度面。
    #[save(6, absent = None)]
    pub(crate) depth: Option<Backdrop>,
}

/// ビューポート `this` の状態。
pub(super) fn viewport<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Viewport, End> {
    let Kind::Viewport(viewport) = kind(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(viewport)
}

/// [`viewport`] の書き換える形。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Viewport, End>)]
pub(super) fn viewport_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Viewport, End> {
    let Kind::Viewport(viewport) = kind_mut(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(viewport)
}

/// 消える装置の、付いていたビューポート `view` を、どの装置にも付いていない物にする。
#[flux_rs::spec(fn(&mut Ddraw, u32))]
pub(in crate::ddraw) fn detached(ddraw: &mut Ddraw, view: u32) {
    if let Some(crate::ddraw::Object { kind: Kind::Viewport(viewport), .. }) = ddraw.objects.get_mut(&view) {
        viewport.device = None;
    }
}

/// IDirect3D2・3::CreateViewport。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out, outer): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3D3::CreateViewport";
    let owner = root_owner(ctx.dll(), API, this.0)?;
    let made = Viewport { owner, device: None, window: None, background: None, lights: Vec::new(), depth: None };
    give(ctx, API, (out, outer), &IDIRECT3DVIEWPORT3, Kind::Viewport(Box::new(made)))
}

/// IDirect3DDevice2・3::AddViewport。既にどれかの装置に付いていれば E_INVALIDARG。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn add_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, view): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::AddViewport";
    let core = core_of(ctx.dll(), this.0);
    any_early(ctx.dll(), API, core)?;
    if viewport(ctx.dll(), API, view.0)?.device.is_some() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    retain(ctx, API, view.0)?;
    viewport_mut(ctx.dll_mut(), API, view.0)?.device = Some(core);
    any_early_mut(ctx.dll_mut(), API, core)?.viewports.push(view.0);
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice2・3::DeleteViewport。
///
/// 実機: 選んでいるビューポートを外すと選んだものは無くなるが、Direct3D 5 の装置は、選んだときに増やした参照を手放さない
/// (guest/d3d6view.golden の delete)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn delete_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, view): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::DeleteViewport";
    let core = core_of(ctx.dll(), this.0);
    let early = any_early_mut(ctx.dll_mut(), API, core)?;
    if !early.viewports.contains(&view.0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    early.viewports.retain(|at| *at != view.0);
    let chosen = early.current == Some(view.0);
    if chosen {
        early.current = None;
    }
    let freed = chosen && early.edition == Edition::Third;
    viewport_mut(ctx.dll_mut(), API, view.0)?.device = None;
    if freed {
        drop_ref(ctx, view.0)?;
    }
    drop_ref(ctx, view.0)?;
    Ok(Reply::Return(DD_OK))
}

/// 並びをたどった先をゲストへ渡す。尽きれば NULL を書いて DD_OK、たどれなければ NULL を書いて E_INVALIDARG。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, Option<u32>, Va) -> Result<Reply, End>)]
fn hand(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, found: Option<u32>, out: Va) -> Result<Reply, End> {
    match found {
        Some(at) if at != 0 => {
            lend(ctx, api, out.get(), at)?;
            Ok(Reply::Return(DD_OK))
        }
        Some(_) | None => {
            write_out(ctx, api, out.get(), &[0; 4])?;
            Ok(Reply::Return(if found.is_some() { DD_OK } else { E_INVALIDARG }))
        }
    }
}

/// IDirect3DDevice2・3::NextViewport。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Va, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn next_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, from, out, flag): (ComObject, ComObject, Va, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::NextViewport";
    let found = walked(&any_early(ctx.dll(), API, core_of(ctx.dll(), this.0))?.viewports, Walk { from: from.0, flag: flag.0 });
    hand(ctx, API, found, out)
}

/// IDirect3DDevice2・3::SetCurrentViewport。この装置に付いていなければ E_INVALIDARG。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_current_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, view): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::SetCurrentViewport";
    let core = core_of(ctx.dll(), this.0);
    if !any_early(ctx.dll(), API, core)?.viewports.contains(&view.0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    retain(ctx, API, view.0)?;
    if let Some(before) = any_early_mut(ctx.dll_mut(), API, core)?.current.replace(view.0) {
        drop_ref(ctx, before)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice2・3::GetCurrentViewport。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_current_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::GetCurrentViewport";
    let Some(view) = any_early(ctx.dll(), API, core_of(ctx.dll(), this.0))?.current else { return Ok(Reply::Return(D3DERR_NOCURRENTVIEWPORT)) };
    lend(ctx, API, out.get(), view)?;
    Ok(Reply::Return(DD_OK))
}

/// ビューポート `this` の視野を読む。`scaled` は D3DVIEWPORT の形で、決めていなければ深度の 0 と 1 だけを書く。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, (ComObject, Va), bool) -> Result<Reply, End>)]
fn read_window(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (this, out): (ComObject, Va), scaled: bool) -> Result<Reply, End> {
    let window = viewport(ctx.dll(), api, this.0)?.window;
    if read_word(ctx, api, out.get())? != SIZE {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Some(window) = window else {
        if scaled {
            write_words(ctx, api, out.get().wrapping_add(36), &[0, 0x3f80_0000])?;
        }
        return Ok(Reply::Return(D3DERR_VIEWPORTDATANOTSET));
    };
    let words = if scaled { window.as_scaled() } else { window.as_boxed() };
    write_words(ctx, api, out.get().wrapping_add(4), &words)?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DViewport3::GetViewport。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, args: (ComObject, Va)) -> Result<Reply, End> {
    read_window(ctx, "IDirect3DViewport3::GetViewport", args, true)
}

/// IDirect3DViewport3::GetViewport2。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_viewport2(ctx: &mut Ctx<'_, '_, Ddraw>, args: (ComObject, Va)) -> Result<Reply, End> {
    read_window(ctx, "IDirect3DViewport3::GetViewport2", args, false)
}

/// ビューポート `this` の視野を決める。装置に付いていなければ D3DERR_VIEWPORTHASNODEVICE、大きさが違うか、描画先からはみ出すか、
/// 空の視野なら E_INVALIDARG で前のまま。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, (ComObject, Va), bool) -> Result<Reply, End>)]
fn write_window(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (this, given): (ComObject, Va), scaled: bool) -> Result<Reply, End> {
    let Some(device) = viewport(ctx.dll(), api, this.0)?.device else { return Ok(Reply::Return(D3DERR_VIEWPORTHASNODEVICE)) };
    if read_word(ctx, api, given.get())? != SIZE {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let [_, x, y, width, height, a, b, c, d, e, f] = read_words(ctx, api, given.get())?;
    let target = &surface(ctx.dll(), api, any_device7(ctx.dll(), api, device)?.surface)?.plane;
    let area = [x, y, width, height];
    let inside = fits(area, Size { width: target.width(), height: target.height() });
    let window = if scaled { Window::scaled(area, [a, b]) } else { Window::boxed(area, [a, b, c, d, e, f]) };
    let Some(window) = window.filter(|_| inside) else { return Ok(Reply::Return(E_INVALIDARG)) };
    viewport_mut(ctx.dll_mut(), api, this.0)?.window = Some(window);
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DViewport3::SetViewport。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, args: (ComObject, Va)) -> Result<Reply, End> {
    write_window(ctx, "IDirect3DViewport3::SetViewport", args, true)
}

/// IDirect3DViewport3::SetViewport2。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_viewport2(ctx: &mut Ctx<'_, '_, Ddraw>, args: (ComObject, Va)) -> Result<Reply, End> {
    write_window(ctx, "IDirect3DViewport3::SetViewport2", args, false)
}

/// IDirect3DViewport3::SetBackground。番号 0 は E_INVALIDARG。知らない番号は何もせず DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_background(ctx: &mut Ctx<'_, '_, Ddraw>, (this, handle): (ComObject, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::SetBackground";
    viewport(ctx.dll(), API, this.0)?;
    if handle.0 == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if matches!(ctx.dll().objects.get(&handle.0), Some(crate::ddraw::Object { kind: Kind::Material(_), .. })) {
        viewport_mut(ctx.dll_mut(), API, this.0)?.background = Some(handle.0);
    }
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DViewport3::GetBackground。背景の番号と、有るかを書く。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_background(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out, valid): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::GetBackground";
    let background = viewport(ctx.dll(), API, this.0)?.background;
    write_words(ctx, API, out.get(), &[background.absent(Absent::Unset, 0)])?;
    write_words(ctx, API, valid.get(), &[u32::from(background.is_some())])?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DViewport3::AddLight。既にどれかのビューポートに付いていれば D3DERR_LIGHTHASVIEWPORT。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn add_light(ctx: &mut Ctx<'_, '_, Ddraw>, (this, lamp): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DViewport3::AddLight";
    viewport(ctx.dll(), API, this.0)?;
    let light = super::matter::light_mut(ctx.dll_mut(), API, lamp.0)?;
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
    super::matter::light_mut(ctx.dll_mut(), API, lamp.0)?.viewport = None;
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
    } else {
        return Err(unsupported(API, DdrawCase::OtherDirectDrawKind));
    };
    if !part.answers(&read_iid(ctx, API, iid.get())?) {
        return refuse(ctx, API, out.get(), E_NOINTERFACE);
    }
    lend(ctx, API, out.get(), this.0)?;
    Ok(Reply::Return(DD_OK))
}
