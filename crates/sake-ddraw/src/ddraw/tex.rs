//! IDirect3DDevice7 のテクスチャ — SetTexture・GetTexture とテクスチャのステージの
//! ステート (SetTextureStageState・GetTextureStageState)。実機はどちらも検査しない
//! (d3d7tex.golden・d3d7tss.golden)。

use sake::win::args::{ComObject, Index};
use crate::ddraw::cases::DdrawCase;
use super::api::{DD_OK, DDERR_NOPALETTEATTACHED, DDERR_NOTFOUND, DDERR_SURFACEBUSY, E_NOTIMPL, palette_mut, surface_mut};
use super::surface::DDERR_INVALIDOBJECT;
use super::transfer::load;
use super::{Chain, DDSCAPS_TEXTURE, Kind, Palette};
use super::api::kind;
use sake_ddraw_core::creation::{DDSCAPS2_CUBEMAP, DDSCAPS2_MIPMAPSUBLEVEL};
use super::refs::{core_of, drop_ref, retain};
use super::d3d::{any_device7, any_device7_mut};
use super::api::surface;
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::Reply;

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`
/// - 後: 段にテクスチャを据える — 実機は検査しないので NULL も面でないものも段 99 も
///   DD_OK (d3d7tex.golden)。NULL は段を空にする。面なら、どの版で渡しても、作った版の番地を据えてその参照を増やす @test(sake::guests ddshare::the_default_host_matches_windows) @test(sake::guests d3d7tex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照の貸し借りの途中で止まりうる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_texture(ctx: &mut Ctx<'_, '_, Ddraw>, (this, stage, texture): (ComObject, Index, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetTexture";
    let _ = any_device7(ctx.dll(), API, this.0)?;
    let texture = core_of(ctx.dll(), texture.0);
    let known = texture != 0 && ctx.dll().objects.contains_key(&texture);
    if known {
        retain(ctx, API, texture)?;
    }
    let dev = any_device7_mut(ctx.dll_mut(), API, this.0)?;
    let old = dev.textures.iter().position(|(at, _)| *at == stage.0).map(|at| dev.textures.remove(at).1);
    if texture != 0 {
        any_device7_mut(ctx.dll_mut(), API, this.0)?.textures.push((stage.0, texture));
    }
    if let Some(old) = old
        && ctx.dll().objects.contains_key(&old)
    {
        let _ = drop_ref(ctx, old)?;
    }
    Ok(Reply::Return(DD_OK))
}


/// Load で揃えて写す、一つの段の面の組。
#[derive(Clone, Copy)]
struct Pair {
    to: u32,
    from: u32,
}

/// ミップマップの次の段。
fn level_below(ddraw: &Ddraw, api: &'static str, of: u32) -> Result<Option<u32>, End> {
    let (Chain::Whole { parts } | Chain::Part { parts }) = &surface(ddraw, api, of)?.chain else { return Ok(None) };
    for part in parts {
        if surface(ddraw, api, *part)?.caps.caps2 & DDSCAPS2_MIPMAPSUBLEVEL != 0 {
            return Ok(Some(*part));
        }
    }
    Ok(None)
}

/// 一つの段を写す。色表を持つ面どうしなら項目を写し、転送元の色のキーがあれば移す。
fn load_level(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, Pair { to, from }: Pair) -> Result<u32, End> {
    let (target, source) = (surface(ctx.dll(), api, to)?, surface(ctx.dll(), api, from)?);
    if [target, source].iter().any(|one| !one.locks.is_empty() || one.dc.is_some()) {
        return Ok(DDERR_SURFACEBUSY);
    }
    if !target.described.same(&source.described) {
        return Ok(E_NOTIMPL);
    }
    if !target.is(DDSCAPS_TEXTURE) || !source.is(DDSCAPS_TEXTURE) || [target, source].iter().any(|one| one.caps.caps2 & DDSCAPS2_CUBEMAP != 0) {
        return Err(unsupported(api, DdrawCase::OtherTextureLoad));
    }
    if !target.format().is_flat() {
        return Err(unsupported(api, DdrawCase::BlockFormatTransfer));
    }
    let (palette, key, rects) = (target.palette, source.key, (source.plane.bounds(), target.plane.bounds()));
    let entries = match source.palette {
        Some(held) => {
            let Some(palette) = palette else { return Ok(DDERR_NOPALETTEATTACHED) };
            Some((palette, palette_of(ctx.dll(), api, held)?.entries.clone()))
        }
        None => None,
    };
    load(ctx, api, to, from, rects.0, rects.1)?;
    if let Some((palette, entries)) = entries {
        palette_mut(ctx.dll_mut(), api, palette)?.entries = entries;
    }
    if key.is_some() {
        surface_mut(ctx.dll_mut(), api, to)?.key = key;
    }
    Ok(DD_OK)
}

/// IDirect3DTexture2::Load。段ごとに、転送元の面全体を転送先の面全体へ拡大か縮小して写す。
///
/// # 契約
/// - 拒む: テクスチャでない面、キューブマップ、ブロック圧縮の形式なら `End`
/// - 後: NULL は DDERR_INVALIDOBJECT。段ごとに、開いているか Lock している面は DDERR_SURFACEBUSY、形式が違えば E_NOTIMPL、転送元だけが色表を持てば DDERR_NOPALETTEATTACHED。
///   転送元に次の段があって転送先に無ければ、そこまでを写して DDERR_NOTFOUND。他は DD_OK @test(sake::guests d3d6load::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 段の途中で止まりうる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn load_texture(ctx: &mut Ctx<'_, '_, Ddraw>, (this, source): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture2::Load";
    if source.0 == 0 {
        return Ok(Reply::Return(DDERR_INVALIDOBJECT));
    }
    let mut pair = Pair { to: core_of(ctx.dll(), this.0), from: core_of(ctx.dll(), source.0) };
    loop {
        let answer = load_level(ctx, API, pair)?;
        if answer != DD_OK {
            return Ok(Reply::Return(answer));
        }
        let Some(from) = level_below(ctx.dll(), API, pair.from)? else { return Ok(Reply::Return(DD_OK)) };
        let Some(to) = level_below(ctx.dll(), API, pair.to)? else { return Ok(Reply::Return(DDERR_NOTFOUND)) };
        pair = Pair { to, from };
    }
}

/// 色表のオブジェクトの状態。
fn palette_of<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Palette, End> {
    let Kind::Palette(palette) = kind(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(palette)
}
