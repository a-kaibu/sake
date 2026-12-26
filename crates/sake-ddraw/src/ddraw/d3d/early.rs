//! Direct3D 2・5・6 (IDirect3DDevice・2・3) の装置を作る方法と問い合わせ。
//!
//! 装置の状態の大半は Direct3D 7 の装置と同じ形で持つ。Direct3D 2 の装置は面の QueryInterface で得る、面のもう一つのインターフェイスで、
//! 参照は面が数える (guest/d3d6make.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::guest::Va;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{CLASS_E_NOAGGREGATION, Interface};
use sake::win::api::unsupported;
use sake::win::{Reply, state};
use sake_ddraw_core::texels::Texels;
use sake_ddraw_core::matrices::Matrices;
use sake_ddraw_core::tracking::{Counts, Executed, STATS_BYTES};
use sake_ddraw_core::legacy::{LATER, LIGHT_STATES, first_state, has_light_state};
use sake_ddraw_core::caps::{hardware, record, software};
use sake_num::Clamped;
use sake::win::args::{Index, Number, ValueType};
use sake_ddraw_core::devices::{DeviceFace, Edition, Named, Refusal, rasterizer_of};

use super::device::{initial_viewport, made, unusable_target};
use super::{E_INVALIDARG, E_NOINTERFACE, any_device7, any_device7_mut};
use crate::ddraw::Ddraw;
use crate::ddraw::api::{DD_OK, DDERR_NOPALETTEATTACHED, read_in, kind, read_word, surface, write_words, surface_mut, write_out};
use crate::ddraw::ask::{query_interface_surface, read_iid};
use crate::ddraw::cases::DdrawCase;
use crate::ddraw::faces::{Direct3dVersion, Known, TextureVersion};
use crate::ddraw::refs::{core_of, d3d_face, lend, new_object, retain, texture_face};
use crate::ddraw::vtables::{IDIRECT3DDEVICE, IDIRECT3DDEVICE2, IDIRECT3DDEVICE3};
use crate::ddraw::{DDSCAPS_3DDEVICE, Early, Kind, Owner, Rasterizer};
use sake_raster::surface::plane::Format;

/// インターフェイスの仮想関数の表。IUnknown は Direct3D 2 の表を渡す。呼べるのは頭の三つの方法だけで、どの表の頭も同じである。
const fn interface(face: DeviceFace) -> &'static Interface {
    match face {
        DeviceFace::Unknown | DeviceFace::First => &IDIRECT3DDEVICE,
        DeviceFace::Second => &IDIRECT3DDEVICE2,
        DeviceFace::Third => &IDIRECT3DDEVICE3,
    }
}

/// 装置を作れないときに返す値。
const fn refused(refusal: Refusal) -> u32 {
    match refusal {
        Refusal::NoInterface => E_NOINTERFACE,
        Refusal::Invalid => E_INVALIDARG,
    }
}

/// 描画先の面 `target` に、GUID `wanted` の装置を作る。
///
/// 実機の確かめる順は、知らない GUID、描画先の性質、描画先の色表、描画先の置き場、参照の装置と NULL の装置 (guest/d3d6make.golden)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, (u32, u32), &[u8], Edition) -> Result<Result<u32, u32>, End>)]
fn build(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (root, target): (u32, u32), wanted: &[u8], edition: Edition) -> Result<Result<u32, u32>, End> {
    let chosen = rasterizer_of(Named::of(wanted), edition.entry());
    if chosen == Err(Refusal::Invalid) {
        return Ok(Err(E_INVALIDARG));
    }
    // 参照の装置と NULL の装置も、ソフトウェアの装置と同じに描画先を確かめてから断る。
    let drawn = surface(ctx.dll(), api, target)?;
    let tried = match chosen {
        Ok(rasterizer) => rasterizer,
        Err(Refusal::NoInterface | Refusal::Invalid) => Rasterizer::Rgb,
    };
    // Direct3D 7 と違い、色表の無いことを描画先の置き場より先に確かめる (guest/d3d6make.golden の hal)。
    if drawn.is(DDSCAPS_3DDEVICE) && matches!(drawn.plane.format(), Format::Indexed8) && drawn.palette.is_none() {
        return Ok(Err(DDERR_NOPALETTEATTACHED));
    }
    if let Some(error) = unusable_target(drawn, tried) {
        return Ok(Err(error));
    }
    let rasterizer = match chosen {
        Ok(rasterizer) => rasterizer,
        Err(refusal) => return Ok(Err(refused(refusal))),
    };
    let mut device = made(rasterizer, Owner::borrowed(drawn.owner.face), (root, target), initial_viewport(&drawn.plane));
    for (index, slot) in device.states.iter_mut().enumerate() {
        // 136 から後ろは Direct3D 7 の状態で、ゲストの置いた値は別に覚える。
        *slot = if index < LATER { first_state(edition, index).absent(Absent::Unset, 0) } else { 0 };
    }
    // 実機: 深度の面が貼り付いた描画先では ZENABLE (7) は 1 になる。
    if drawn.zbuf().is_some()
        && let Some(slot) = device.states.get_mut(7)
    {
        *slot = 1;
    }
    device.early = Some(Early { edition, faces: Known::new(), light_states: LIGHT_STATES, later: [u32::MAX; 120], viewports: Vec::new(), current: None, seconds: Vec::new(), batch: None, texels: Texels::default(), counts: Counts::default(), tracked: (true, true), matrices: Matrices::default(), executed: Executed::default() });
    Ok(Ok(new_object(ctx, interface(edition.face()), Kind::Device7(Box::new(device)))?))
}

/// IDirect3D2 と IDirect3D3 の CreateDevice。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, (u32, u32, u32, u32), Edition) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (this, guid, target, out): (u32, u32, u32, u32), edition: Edition) -> Result<Reply, End> {
    let wanted = read_in(ctx, api, guid, 16)?;
    match build(ctx, api, (this, target), &wanted, edition)? {
        Ok(device) => {
            retain(ctx, api, target)?;
            write_out(ctx, api, out, &device.to_le_bytes())?;
            Ok(Reply::Return(DD_OK))
        }
        Err(error) => {
            write_out(ctx, api, out, &[0; 4])?;
            Ok(Reply::Return(error))
        }
    }
}

/// IDirect3D2::CreateDevice。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_device_second(ctx: &mut Ctx<'_, '_, Ddraw>, (this, guid, target, out): (ComObject, Va, ComObject, Va)) -> Result<Reply, End> {
    create(ctx, "IDirect3D2::CreateDevice", (this.0, guid.get(), target.0, out.get()), Edition::Second)
}

/// IDirect3D3::CreateDevice。集約は受けず、出力先には触れない。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_device_third(ctx: &mut Ctx<'_, '_, Ddraw>, (this, guid, target, out, outer): (ComObject, Va, ComObject, Va, ComObject)) -> Result<Reply, End> {
    if outer.0 != 0 {
        return Ok(Reply::Return(CLASS_E_NOAGGREGATION));
    }
    create(ctx, "IDirect3D3::CreateDevice", (this.0, guid.get(), target.0, out.get()), Edition::Third)
}

/// 面 `this` に装置の GUID `wanted` を問い合わせた答え (Direct3D 2 の装置)。同じ面の装置はいつも同じ番地。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, &[u8; 16]) -> Result<Result<u32, u32>, End>)]
pub(in crate::ddraw) fn device_of_surface(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, wanted: &[u8; 16]) -> Result<Result<u32, u32>, End> {
    let named = Named::of(wanted);
    if rasterizer_of(named, sake_ddraw_core::devices::Entry::Early) == Err(Refusal::Invalid) {
        return Ok(Err(E_INVALIDARG));
    }
    if let Some(known) = surface(ctx.dll(), api, this)?.device {
        if Named::Drawing(any_device7(ctx.dll(), api, known)?.rasterizer) != named {
            return Err(unsupported(api, DdrawCase::SecondDeviceOfSurface));
        }
        return Ok(Ok(known));
    }
    let owner = surface(ctx.dll(), api, this)?.owner.face;
    let built = build(ctx, api, (owner, this), wanted, Edition::First { counts: this })?;
    if let Ok(device) = built {
        surface_mut(ctx.dll_mut(), api, this)?.device = Some(device);
    }
    Ok(built)
}

/// IDirect3DDevice2 と IDirect3DDevice3 の QueryInterface。参照はどのインターフェイスも一つの数で数える。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn query_interface_device(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::QueryInterface";
    let core = core_of(ctx.dll(), this.0);
    let edition = any_early(ctx.dll(), API, core)?.edition;
    if let Edition::First { counts } = edition {
        // Direct3D 2 の装置は面の集まりの一つで、問い合わせは面が答える。
        return query_interface_surface(ctx, (ComObject(counts), iid, out));
    }
    let wanted = read_iid(ctx, API, iid.get())?;
    let Some(face) = DeviceFace::of_iid(&wanted, edition.face()) else {
        write_out(ctx, API, out.get(), &[0; 4])?;
        return Ok(Reply::Return(E_NOINTERFACE));
    };
    let known = if face == edition.face() { Some(core) } else { any_early(ctx.dll(), API, core)?.faces.find(face) };
    let at = if let Some(at) = known {
        at
    } else {
        let at = new_object(ctx, interface(face), Kind::DeviceFace { core })?;
        any_early_mut(ctx.dll_mut(), API, core)?.faces.add(face, at)?;
        at
    };
    lend(ctx, API, out.get(), at)?;
    Ok(Reply::Return(DD_OK))
}

/// Direct3D 6 までの装置の GetDirect3D。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_direct3d_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::GetDirect3D";
    let device = any_device7(ctx.dll(), API, core_of(ctx.dll(), this.0))?;
    let (maker, first) = (device.d3d, matches!(device.early.as_ref().map(|early| early.edition), Some(Edition::First { .. })));
    // 最初の装置は面の持ち主の DirectDraw で作り、その IDirect3D を返す (guest/d3d1dev.golden)。
    let d3d = if first { d3d_face(ctx, API, maker, Direct3dVersion::First)? } else { maker };
    lend(ctx, API, out.get(), d3d)?;
    Ok(Reply::Return(DD_OK))
}

/// Direct3D 6 までの装置 `this` の、版だけの状態。
pub(in crate::ddraw) fn any_early<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Early, End> {
    any_device7(ddraw, api, this)?.early.as_ref().ok_or(unsupported(api, DdrawCase::OtherDirectDrawKind))
}

/// [`any_early`] の書き換える形。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Early, End>)]
pub(super) fn any_early_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Early, End> {
    any_device7_mut(ddraw, api, this)?.early.as_mut().ok_or(unsupported(api, DdrawCase::OtherDirectDrawKind))
}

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
    let bound = value.0 == 0 || (any_early(ctx.dll(), API, core)?.edition != Edition::Third && surface(ctx.dll(), API, value.0).is_ok());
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

/// IDirect3DDevice2・3::GetCaps。渡した大きさの分だけ書くが、先頭の大きさの語はいつも Direct3D 6 の 252 になる (guest/d3d6state.golden)。
/// D3DDEVICEDESC のどの版の大きさでもなければ E_INVALIDARG。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_caps_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, hal, hel): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::GetCaps";
    let core = core_of(ctx.dll(), this.0);
    let rasterizer = any_device7(ctx.dll(), API, core)?.rasterizer;
    let edition = any_early(ctx.dll(), API, core)?.edition;
    let sizes = [read_word(ctx, API, hal.get())?, read_word(ctx, API, hel.get())?];
    if !sizes.iter().all(|size| [172, 204, 252].contains(size)) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let records = [record(hardware(rasterizer)), record(software(rasterizer, edition))];
    for ((out, size), bytes) in [hal, hel].into_iter().zip(sizes).zip(records) {
        write_out(ctx, API, out.get(), bytes.get(..sake::guest::host_len(size)).ok_or(state("能力の大きさ"))?)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// IDirect3D2・3 の、作る物の持ち主の DirectDraw。
pub(super) fn root_owner(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<Owner, End> {
    let Kind::Direct3d { owner, version: _ } = kind(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(Owner::borrowed(*owner))
}

/// IDirect3D の作る物 `made` を作って、その番地を書く。参照 1 の物で、IDirect3D の参照は増えない。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, (Va, ComObject), &Interface, Kind) -> Result<Reply, End>)]
pub(super) fn give(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (out, outer): (Va, ComObject), interface: &'static Interface, made: Kind) -> Result<Reply, End> {
    if outer.0 != 0 {
        return Err(unsupported(api, DdrawCase::Aggregation));
    }
    let at = new_object(ctx, interface, made)?;
    write_out(ctx, api, out.get(), &at.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}
