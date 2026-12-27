//! IDirect3D の装置の列挙 (EnumDevices・FindDevice) と、装置の texture 形式の列挙。

use sake::win::series::{self, OnZero};
use sake::guest::Va;
use sake::win::args::{ComObject, Param};
use crate::ddraw::cases::DdrawCase;

use sake_ddraw_core::listing::{HAL_TEXTURE_FORMATS, Root, described, guid_of, texture_formats};
use sake_ddraw_core::depth::{depth_formats, third_root_depth_formats};
use sake_ddraw_core::devices::Named;

use super::early::any_early;
use super::super::refs::core_of;
use super::super::api::{DD_OK, DDERR_NOTFOUND, kind, read_in, write_out};
use super::super::faces::Direct3dVersion;
use super::super::tables::{DEVICES, FORMATS};
use super::super::Kind;
use super::{E_INVALIDARG, any_device7};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::{Reply, state};
use crate::ddraw::Rasterizer;

const API: &str = "IDirect3D7::EnumDevices";

/// 最初の装置で呼び返しを呼ぶ。装置が無ければ (ありえない) DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Param)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn enum_devices(ctx: &mut Ctx<'_, '_, Ddraw>, (this, target, context): (ComObject, Va, Param)) -> Result<Reply, End> {
    require_d3d7(ctx.dll(), API, this.0)?;
    let devices = DEVICES.iter().map(|dev| vec![Arg::Block(dev.desc.to_vec()), Arg::Block(dev.name.to_vec()), Arg::Block(dev.caps.to_vec()), Arg::Value(context.0)]);
    Ok(series::each(target, devices.collect(), OnZero::Stop, DD_OK))
}

/// IDirect3D・2・3 の版。
fn root_of(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<Root, End> {
    let &Kind::Direct3d { version, .. } = kind(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    match version {
        Direct3dVersion::First => Ok(Root::First),
        Direct3dVersion::Second => Ok(Root::Second),
        Direct3dVersion::Third => Ok(Root::Third),
        Direct3dVersion::Seventh => Err(unsupported(api, DdrawCase::OtherDirectDrawKind)),
    }
}

/// IDirect3D・2・3::EnumDevices。GUID・説明・名前・ハードウェアとソフトウェアの能力で呼び返す。0 が返れば止める。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Param)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn enum_devices_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, target, context): (ComObject, Va, Param)) -> Result<Reply, End> {
    let root = root_of(ctx.dll(), "IDirect3D3::EnumDevices", this.0)?;
    let devices = root.listed().iter().map(|&rasterizer| {
        let [about, name] = described(rasterizer);
        let [hal, hel] = root.records(rasterizer);
        vec![Arg::Block(guid_of(rasterizer).to_vec()), Arg::Block(about.to_vec()), Arg::Block(name.to_vec()), Arg::Block(hal), Arg::Block(hel), Arg::Value(context.0)]
    });
    Ok(series::each(target, devices.collect(), OnZero::Stop, DD_OK))
}

/// IDirect3D・2・3::FindDevice。D3DFINDDEVICESEARCH の GUID (旗 2) の装置か、条件が無ければ HAL の GUID と能力を書く。
/// 無ければ何も書かず DDERR_NOTFOUND。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn find_device(ctx: &mut Ctx<'_, '_, Ddraw>, (this, search, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D3::FindDevice";
    let root = root_of(ctx.dll(), API, this.0)?;
    let asked = read_in(ctx, API, search.get(), 32)?;
    let flags = asked.get(4..8).and_then(|word| word.first_chunk()).map(|word| u32::from_le_bytes(*word));
    let wanted = match flags {
        Some(0) => guid_of(Rasterizer::Hal),
        Some(2) => asked.get(16..32).ok_or(state("装置の GUID"))?,
        _ => return Err(unsupported(API, DdrawCase::OtherDeviceSearch)),
    };
    let Some(rasterizer) = root.find(wanted) else { return Ok(Reply::Return(DDERR_NOTFOUND)) };
    let [hal, hel] = root.records(rasterizer);
    let found = [guid_of(rasterizer), &hal, &hel].concat();
    write_out(ctx, API, out.get().wrapping_add(4), &found)?;
    Ok(Reply::Return(DD_OK))
}


const API_ENUM_FORMATS: &str = "IDirect3DDevice7::EnumTextureFormats";

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`。呼び返しが NULL なら E_INVALIDARG
///   @test(sake::guests d3d7fmt::the_default_host_matches_windows)
/// - 後: 最初の形式で呼び返しを呼ぶ @test(sake::guests d3d7fmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Param)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn enum_texture_formats(ctx: &mut Ctx<'_, '_, Ddraw>, (this, target, context): (ComObject, Va, Param)) -> Result<Reply, End> {
    let rasterizer = any_device7(ctx.dll(), API_ENUM_FORMATS, this.0)?.rasterizer;
    if target.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let blocks: Vec<Vec<u8>> = match rasterizer {
        Rasterizer::Rgb | Rasterizer::Mmx | Rasterizer::Ramp => FORMATS.iter().map(|format| format.to_vec()).collect(),
        Rasterizer::Hal | Rasterizer::Tnl => HAL_TEXTURE_FORMATS.iter().map(|format| sake::guest::le_bytes(format)).collect(),
    };
    let formats = blocks.into_iter().map(|block| vec![Arg::Block(block), Arg::Value(context.0)]);
    Ok(series::each(target, formats.collect(), OnZero::Stop, DD_OK))
}

/// IDirect3D3::EnumZBufferFormats。装置の GUID ごとの形式で呼び返しを順に呼び、0 が返れば止める。
///
/// # 契約
/// - 拒む: 呼び返しが NULL か、並べない装置の GUID なら E_INVALIDARG @test(sake::guests d3d3zfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, Param)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn enum_zbuffer_formats_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, guid, target, context): (ComObject, Va, Va, Param)) -> Result<Reply, End> {
    const API: &str = "IDirect3D3::EnumZBufferFormats";
    root_of(ctx.dll(), API, this.0)?;
    let wanted = read_in(ctx, API, guid.get(), 16)?;
    let Some(formats) = third_root_depth_formats(Named::of(&wanted)).filter(|_| target.get() != 0) else { return Ok(Reply::Return(E_INVALIDARG)) };
    let args = formats.iter().map(|format| vec![Arg::Block(sake::guest::le_bytes(format)), Arg::Value(context.0)]);
    Ok(series::each(target, args.collect(), OnZero::Stop, DD_OK))
}

/// `this` が IDirect3D7 のオブジェクトであることを確かめる。
fn require_d3d7(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<(), End> {
    let object = ddraw.objects.get(&this).ok_or(unsupported(api, DdrawCase::NotDirectDrawObject))?;
    if !matches!(object.kind, Kind::Direct3d { .. }) {
        return Err(unsupported(api, DdrawCase::NotDirect3d7));
    }
    Ok(())
}

/// IDirect3D7::EnumZBufferFormats。装置の GUID ごとの形式で呼び返しを順に呼び、0 が返れば止める。
///
/// # 契約
/// - 後: RGB Emulation と MMX Emulation は 16 ビットとステンシル付きの順 (ddzdraw.golden) @test(sake::guests ddzdraw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, Param)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn enum_zbuffer_formats(ctx: &mut Ctx<'_, '_, Ddraw>, (this, guid, target, context): (ComObject, Va, Va, Param)) -> Result<Reply, End> {
    const API: &str = "IDirect3D7::EnumZBufferFormats";
    require_d3d7(ctx.dll(), API, this.0)?;
    let wanted = read_in(ctx, API, guid.get(), 16)?;
    let args = depth_formats(Named::of(&wanted)).iter().map(|format| vec![Arg::Block(sake::guest::le_bytes(format)), Arg::Value(context.0)]);
    Ok(series::each(target, args.collect(), OnZero::Stop, DD_OK))
}

/// # 契約
/// - 拒む: IDirect3D7 のオブジェクトでなければ `End`
/// - 後: 管理テクスチャを持たない実装なので何もせず DD_OK (実機: d3d7load.golden の evict)
///   @test(sake::guests d3d7load::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn evict_managed_textures(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API_EVICT: &str = "IDirect3D7::EvictManagedTextures";
    require_d3d7(ctx.dll(), API_EVICT, this.0)?;
    Ok(Reply::Return(DD_OK))
}


/// IDirect3DDevice2・3::EnumTextureFormats。呼び返しが NULL なら E_INVALIDARG。0 が返れば止めて DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Param)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn enum_texture_formats_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, target, context): (ComObject, Va, Param)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::EnumTextureFormats";
    let edition = any_early(ctx.dll(), API, core_of(ctx.dll(), this.0))?.edition;
    if target.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let formats = texture_formats(edition, &FORMATS).into_iter().map(|block| vec![Arg::Block(block), Arg::Value(context.0)]);
    Ok(series::each(target, formats.collect(), OnZero::Stop, DD_OK))
}
