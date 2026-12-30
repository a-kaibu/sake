//! ID3D10Device の描画の段の方法のうち、引数か返す面が ID3D11DeviceContext と違うもの。
//!
//! 同じ引数のものは仮想関数の表から直ちの文脈の方法をそのまま呼ぶ。

use sake_d3d11_core::object::device::FormatUse;
use sake_d3d11_core::address::Slots;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, DataLength, DxgiFormat, Index, Number};
use sake::win::ctx::Ctx;
use sake_d3d11_core::faces::Face;
use sake_d3d11_core::formats::support;
use sake_d3d11_core::pipeline::Slot;
use sake_d3d11_core::raster::{from_ten, to_ten};
use sake_d3d11_core::ten::after_ten;
use super::bind::{gs_get_shader_resources, om_get_render_targets, pointers, ps_get_shader_resources, vs_get_shader_resources};
use super::constants::{gs_get_constant_buffers, gs_get_samplers, ps_get_constant_buffers, ps_get_samplers, vs_get_constant_buffers, vs_get_samplers};
use super::input::{ia_get_index_buffer, ia_get_vertex_buffers, ia_set_vertex_buffers, so_get_targets};
use super::query::get_predication;
use super::raster::{keep_viewports, list, om_get_blend_state, om_get_depth_stencil_state, report, rs_get_state};
use super::shader::{gs_get_shader, gs_set_shader, ia_get_input_layout, ps_get_shader, ps_set_shader, vs_get_shader, vs_set_shader};
use super::formats::{check_multisample_quality_levels, write_support};
use crate::dxgi::{Dxgi, E_INVALIDARG};
use crate::dxgi::object::{face, put, put_words};
mod shaders;
mod state;
pub(super) use shaders::*;
pub(super) use state::*;

/// 出力先 `out` の `count` 個のポインタ (NULL の出力先は無いもの) を、面 `shown` の番地に差し替える。
///
/// # 契約
/// - 拒む: 読み書きできない番地か、オブジェクトでないポインタなら `End`
/// - 後: NULL でないポインタは同じオブジェクトの面 `shown`。参照の数は変えない @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (u32, u32), Face) -> Result<(), End>)]
fn reface(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (out, count): (u32, u32), shown: Face) -> Result<(), End> {
    if out == 0 {
        return Ok(());
    }
    let mut shows = Vec::new();
    for this in pointers(ctx, api, out, count)? {
        if this == 0 {
            shows.push(0);
        } else {
            let id = ctx.dll().id(api, this)?;
            shows.push(face(ctx, id, shown)?);
        }
    }
    put_words(ctx, api, Va::new(out), shows)
}

/// ID3D10Device1::GetPredication。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 条件の D3D10 の面 (参照を一つ増やす) か NULL と、その値 @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_predication10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out, value): (ComObject, Va, Va)) -> Result<Reply, End> {
    let reply = get_predication(ctx, (this, out, value))?;
    reface(ctx, "ID3D10Device1::GetPredication", (out.get(), 1), Face::D3d10Query)?;
    Ok(reply)
}

/// ID3D10Device1::SetTextFilterSize。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 何も覚えない @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Number, Number)) -> Result<Reply, End>)]
pub(super) fn set_text_filter_size10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, _width, _height): (ComObject, Number, Number)) -> Result<Reply, End> {
    ctx.dll().device("ID3D10Device1::SetTextFilterSize", this.0)?;
    Ok(Reply::Return(0))
}

/// ID3D10Device1::GetTextFilterSize。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: NULL でない出力先に 0 @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_text_filter_size10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, width, height): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Device1::GetTextFilterSize";
    ctx.dll().device(API, this.0)?;
    for out in [width, height] {
        if out.get() != 0 {
            put(ctx, API, out.get(), &0u32.to_le_bytes())?;
        }
    }
    Ok(Reply::Return(0))
}

/// ID3D10Device1::CheckFormatSupport。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。書けない出力先は access violation
/// - 後: 装置の機能の段の旗を書いて S_OK。無い形は 0 を書いて E_FAIL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DxgiFormat, Va)) -> Result<Reply, End>)]
pub(super) fn check_format_support10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, format, out): (ComObject, DxgiFormat, Va)) -> Result<Reply, End> {
    let (_, device) = ctx.dll().device("ID3D10Device1::CheckFormatSupport", this.0)?;
    let uses = device.ten_support(FormatUse { format: format.0, support: support(format.0) });
    write_support(ctx, uses, out)
}

/// ID3D10Device1::CheckMultisampleQualityLevels。
///
/// # 契約
/// - 拒む: 装置でないポインタ、書けない出力先なら `End`
/// - 後: D3D10 に無い形は何も書かず E_INVALIDARG。他は ID3D11Device と同じ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DxgiFormat, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn check_multisample_quality_levels10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, format, count, out): (ComObject, DxgiFormat, DataLength, Va)) -> Result<Reply, End> {
    ctx.dll().device("ID3D10Device1::CheckMultisampleQualityLevels", this.0)?;
    if after_ten(format.0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    check_multisample_quality_levels(ctx, (this, format, count, out))
}
