//! IDirect3DTexture9 と IDirect3DCubeTexture9 の中身: 作ること、段の形、段の面、Lock。
//!
//! 実機 (guest/d3d9init.golden): 大きさ 0・16384 より大きい一辺・段の多すぎる数・使えない形式・MANAGED の動的なテクスチャ・DEFAULT で
//! ないか動的な描く先のテクスチャは D3DERR_INVALIDCALL で出力先に NULL を書く。段の数 0 は 1x1 までの全ての段。画素は 0 で始まる。
//!
//! 実機 (guest/d3d9cube.golden): 立方体は六つの面がそれぞれ全ての段を持ち、面ごとの領域を 32 バイトの倍数に揃えて順に並べる。形式 0 と、深度の
//! 使い道と、六つの面が 32 ビットに収まらない大きさも INVALIDCALL。

use sake_d3d9_core::d3d9::bits::Mip;
use sake_raster::geom::Size;
use sake_save::Save;
use sake::win::args::{ComObject, D3dFormat, D3dPool, Flags, Index, Number};
use std::rc::Rc;

use sake_d3d9_core::d3d9::bits::{A8R8G8B8, X8R8G8B8, full_chain, level_size};
use sake_d3d9_core::d3d9::layout::{Faces, Step};
use super::object::counts::retain;
use super::device::USAGE_RENDERTARGET;
use super::image::{Extent, Image, POOL_DEFAULT, POOL_MANAGED, POOL_SCRATCH, POOL_SYSTEMMEM, Pixels, Shape, Spot, lock_image, put_or_raise, put_words, unlock_image};
use super::object::{Kind, Surface, VolumeLevel, give_child, new_object};
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake_d3d9_core::common::Dirty;
use sake_d3d9_core::d3d9::surface::Cuboid;
use sake_raster::geom::Rect;
use sake::win::state;

#[cfg(test)]
mod tests;

mod types;
mod create;

pub(in crate::d3d9) use types::*;
pub(in crate::d3d9) use create::*;

/// D3DUSAGE_AUTOGENMIPMAP。
pub(super) const USAGE_AUTOGEN: u32 = 0x400;
/// 段を自動で作る描く先。
const AUTOGEN_TARGET: u32 = USAGE_AUTOGEN | USAGE_RENDERTARGET;
/// D3DTEXF_LINEAR。
const LINEAR: u32 = 2;
/// D3DUSAGE_DYNAMIC。
pub(super) const USAGE_DYNAMIC: u32 = 0x200;
/// D3DUSAGE_DYNAMIC と D3DUSAGE_RENDERTARGET の組。
const DYNAMIC_TARGET: u32 = USAGE_DYNAMIC | USAGE_RENDERTARGET;
/// テクスチャの一辺の最大 (D3DCAPS9 の MaxTextureWidth)。
pub(super) const LARGEST: u32 = 0x4000;
/// D3DRTYPE_TEXTURE。
const TYPE_TEXTURE: u32 = 3;
/// D3DRTYPE_CUBETEXTURE。
const TYPE_CUBE: u32 = 5;
/// D3DUSAGE_DEPTHSTENCIL。
const USAGE_DEPTH: u32 = 2;
/// D3DRTYPE_VOLUMETEXTURE。
const TYPE_VOLUME: u32 = 4;
/// D3DFMT_D16。
const D16: u32 = 80;

/// IDirect3DResource9::GetType — テクスチャの D3DRESOURCETYPE。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 形の D3DRESOURCETYPE @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows) @test(sake::guests d3d9volume::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn texture_type(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(match ctx.dll().texture("IDirect3DBaseTexture9::GetType", this.0)?.form {
        Form::Flat => TYPE_TEXTURE,
        Form::Cube => TYPE_CUBE,
        Form::Volume => TYPE_VOLUME,
    }))
}

/// IDirect3DBaseTexture9::GetLevelCount。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 段の数 @test(sake::guests d3d9init::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_level_count(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    let levels = ctx.dll().texture("IDirect3DBaseTexture9::GetLevelCount", this.0)?.shapes().len();
    Ok(Reply::Return(u32::try_from(levels).map_err(|_| state("テクスチャの段の数"))?))
}

/// IDirect3DTexture9::GetLevelDesc と IDirect3DCubeTexture9::GetLevelDesc。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 段が無ければ INVALIDCALL で何も書かず、在れば D3DSURFACE_DESC。書けない出力先ならアクセス違反の例外 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_level_desc(ctx: &mut Ctx<'_, '_, D3d9>, (this, level, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture9::GetLevelDesc";
    let texture = ctx.dll().texture(API, this.0)?;
    let (form, image) = (texture.form, texture.image(Place::of(0, level.0)));
    let Some(image) = image else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let written = match form {
        Form::Flat | Form::Cube => {
            let desc = image.desc();
            put_or_raise(ctx, out.get(), &desc)?
        }
        Form::Volume => {
            let desc = image.shape.volume_desc();
            put_or_raise(ctx, out.get(), &desc)?
        }
    };
    Ok(Reply::after(written, Reply::Return(D3D_OK)))
}

/// 場所 `place` の段の面を `out` に書く。同じ段はいつも同じ面で、面の参照はテクスチャの参照。
///
/// # 契約
/// - 拒む: テクスチャでないか、尽きた資源なら `api` の `End`
/// - 後: 面か段が無ければ NULL を書いて INVALIDCALL、在ればその段の面を書き、テクスチャの参照が一つ増える。書けない出力先なら何も変えずアクセス違反の例外 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 面を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Place, u32) -> Result<Reply, End>)]
pub(super) fn give_level(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, place: Place, out: u32) -> Result<Reply, End> {
    let known = ctx.dll().texture(api, this)?.level(place).map(|level| level.surface);
    if let Err(raised) = put_or_raise(ctx, out, &[0])? {
        return Ok(raised);
    }
    let Some(known) = known else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let surface = if let Some(surface) = known {
        surface
    } else {
        let kind = match ctx.dll().texture(api, this)?.form {
            Form::Flat | Form::Cube => Kind::Surface(Surface::Level { texture: this, level: place.level, face: place.face }),
            Form::Volume => Kind::Volume(VolumeLevel { texture: this, level: place.level }),
        };
        let made = new_object(ctx, 0, kind)?;
        let texture = ctx.dll_mut().texture_mut(api, this)?;
        if let Some(level) = texture.index(place).and_then(|index| texture.levels.get_mut(index)) {
            level.surface = Some(made);
        }
        made
    };
    retain(ctx.dll_mut(), api, surface)?;
    put_words(ctx, api, out, &[surface])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DTexture9::GetSurfaceLevel。
///
/// # 契約
/// - 拒む: テクスチャでないか、尽きた資源なら `End`
/// - 後: 段 `level` の [`give_level`] @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 面を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_surface_level(ctx: &mut Ctx<'_, '_, D3d9>, (this, level, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    give_level(ctx, "IDirect3DTexture9::GetSurfaceLevel", this.0, Place::of(0, level.0), out.get())
}

/// テクスチャ `this` の場所 `place` の段の Lock。規則は [`lock_image`]。
///
/// # 契約
/// - 拒む: テクスチャでないか、[`lock_image`] が拒めば `api` の `End`
/// - 後: 面か段が無ければ INVALIDCALL、在ればその段の [`lock_image`] @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Place, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn lock_level(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, place: Place, (out, rect, flags): (u32, u32, u32)) -> Result<Reply, End> {
    match ctx.dll().texture(api, this)?.level(place) {
        Some(_) => lock_image(ctx, api, Spot::Level(this, place), out, rect, flags),
        None => Ok(Reply::Return(INVALIDCALL)),
    }
}

/// テクスチャ `this` の場所 `place` の段の Lock を解く。
///
/// # 契約
/// - 拒む: テクスチャでなければ `api` の `End`
/// - 後: 面か段が無ければ INVALIDCALL、在れば段は Lock していない @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Place) -> Result<Reply, End>)]
pub(super) fn unlock_level(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, place: Place) -> Result<Reply, End> {
    match ctx.dll().texture(api, this)?.level(place) {
        Some(_) => Ok(Reply::Return(unlock_image(ctx.dll_mut(), api, Spot::Level(this, place))?)),
        None => Ok(Reply::Return(INVALIDCALL)),
    }
}

/// IDirect3DTexture9::LockRect。
///
/// # 契約
/// - 拒む: テクスチャでないか、[`lock_image`] が拒めば `End`
/// - 後: 段 `level` の [`lock_level`] @test(sake::guests d3d9init::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn lock_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, level, out, rect, flags): (ComObject, Index, Va, Va, Flags)) -> Result<Reply, End> {
    lock_level(ctx, "IDirect3DTexture9::LockRect", this.0, Place::of(0, level.0), (out.get(), rect.get(), flags.0))
}

/// IDirect3DTexture9::UnlockRect。
///
/// # 契約
/// - 拒む: テクスチャでなければ `End`
/// - 後: 段 `level` の [`unlock_level`] @test(sake::guests d3d9init::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn unlock_texture(ctx: &mut Ctx<'_, '_, D3d9>, (this, level): (ComObject, Index)) -> Result<Reply, End> {
    unlock_level(ctx, "IDirect3DTexture9::UnlockRect", this.0, Place::of(0, level.0))
}
