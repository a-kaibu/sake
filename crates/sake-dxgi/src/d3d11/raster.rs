//! 描く範囲・切り抜き・混ぜ方・深さの試し方を文脈に渡し、尋ねる方法。

use sake_d3d11_core::address::stencil_reference;
use sake_num::{Absent, OrAbsent as _};
use sake::win::args::{ComObject, Flags, Number};
use sake_d3d11_core::pipeline::Slot;
use super::bind::{attach, hand};
use sake_d3d11_core::states::Class;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::{put, put_words};
use sake_d3d11_core::lives::Id;

/// 1.0。
const ONE: u32 = 0x3F80_0000;

/// 面 `this` の、種類 `class` の状態 (NULL は空)。
pub(super) fn chosen(dxgi: &Dxgi, api: &'static str, this: u32, class: Class) -> Result<Option<Id>, End> {
    if this == 0 {
        return Ok(None);
    }
    let id = dxgi.id(api, this)?;
    if dxgi.state_of(id, class).is_some() { Ok(Some(id)) } else { Err(unsupported(api, D3d11Case::NotState)) }
}

/// ID3D11DeviceContext::OMSetBlendState。
///
/// # 契約
/// - 拒む: 文脈と混ぜ方の状態でないか、読めない番地なら `End`
/// - 後: 混ぜ方の状態 (NULL なら空)・混ぜる係数 (NULL なら全て 1)・標本の覆いが渡した値 @test(sake::guests d3d11use::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn om_set_blend_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, blend, factor, mask): (ComObject, ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMSetBlendState";
    let context = ctx.dll().context(API, this.0)?;
    let new = chosen(ctx.dll(), API, blend.0, Class::Blend)?;
    let factor = super::create::words(ctx, API, factor.get())?.absent(Absent::Omitted, [ONE; 4]);
    let pipeline = ctx.dll_mut().pipeline_mut(context)?;
    (pipeline.factor, pipeline.mask) = (factor, mask.0);
    attach(ctx, context, Slot::Blend, new)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::OMGetBlendState。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 混ぜ方の状態 (参照を一つ増やす) か NULL・混ぜる係数・標本の覆いを書く。NULL の出力先には書かない @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn om_get_blend_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, blend, factor, mask): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMGetBlendState";
    let context = ctx.dll().context(API, this.0)?;
    hand(ctx, API, context, Slot::Blend, blend.get())?;
    let pipeline = ctx.dll().pipeline(context)?;
    let (known, covered) = (pipeline.factor, pipeline.mask);
    if factor.get() != 0 {
        put_words(ctx, API, factor, known)?;
    }
    if mask.get() != 0 {
        put(ctx, API, mask.get(), &covered.to_le_bytes())?;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::OMSetDepthStencilState。
///
/// # 契約
/// - 拒む: 文脈と深さの状態でなければ `End`
/// - 後: 深さの状態 (NULL なら空) と、下の 8 ビットのステンシルの基準が渡した値 @test(sake::guests d3d11use::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Number)) -> Result<Reply, End>)]
pub(super) fn om_set_depth_stencil_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, depth, reference): (ComObject, ComObject, Number)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMSetDepthStencilState";
    let context = ctx.dll().context(API, this.0)?;
    let new = chosen(ctx.dll(), API, depth.0, Class::Depth)?;
    ctx.dll_mut().pipeline_mut(context)?.reference = stencil_reference(reference.0);
    attach(ctx, context, Slot::DepthState, new)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::OMGetDepthStencilState。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 深さの状態 (参照を一つ増やす) か NULL と、ステンシルの基準を書く。NULL の出力先には書かない @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn om_get_depth_stencil_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, depth, reference): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMGetDepthStencilState";
    let context = ctx.dll().context(API, this.0)?;
    hand(ctx, API, context, Slot::DepthState, depth.get())?;
    if reference.get() != 0 {
        let known = ctx.dll().pipeline(context)?.reference;
        put(ctx, API, reference.get(), &known.to_le_bytes())?;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::RSSetState。
///
/// # 契約
/// - 拒む: 文脈と塗り方の状態でなければ `End`
/// - 後: 塗り方がその状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn rs_set_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, raster): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::RSSetState";
    let context = ctx.dll().context(API, this.0)?;
    let new = chosen(ctx.dll(), API, raster.0, Class::Raster)?;
    attach(ctx, context, Slot::Raster, new)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::RSGetState。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 塗り方の状態 (参照を一つ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn rs_get_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::RSGetState";
    let context = ctx.dll().context(API, this.0)?;
    hand(ctx, API, context, Slot::Raster, out.get())?;
    Ok(Reply::Return(0))
}
