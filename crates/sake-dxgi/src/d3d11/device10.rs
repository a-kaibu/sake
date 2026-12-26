//! ID3D10Device の描画の段の方法のうち、引数か返す面が ID3D11DeviceContext と違うもの。
//!
//! 同じ引数のものは仮想関数の表から直ちの文脈の方法をそのまま呼ぶ。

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

/// 出力先 `out` の `count` 個のポインタ (NULL の出力先は無いもの) を、面 `shown` の番地に差し替える。
///
/// # 契約
/// - 拒む: 読み書きできない番地か、オブジェクトでないポインタなら `End`
/// - 後: NULL でないポインタは同じオブジェクトの面 `shown`。参照の数は変えない @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 差し替える途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読んで書くだけ)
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

/// ID3D10Device1::VSSetShader。
///
/// # 契約
/// - 拒む: 文脈にできない面か、その段のシェーダでなければ `End`
/// - 後: クラスの実体を渡さない、直ちの文脈の設定と同じ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn vs_set_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, shader): (ComObject, ComObject)) -> Result<Reply, End> {
    vs_set_shader(ctx, (this, shader, Va::new(0), DataLength(0)))
}

/// ID3D10Device1::VSGetShader。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 結び付けたシェーダの D3D10 の面 (参照を一つ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn vs_get_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let reply = vs_get_shader(ctx, (this, out, Va::new(0), Va::new(0)))?;
    reface(ctx, "ID3D10Device1::VSGetShader", (out.get(), 1), Face::D3d10VertexShader)?;
    Ok(reply)
}

/// ID3D10Device1::GSSetShader。
///
/// # 契約
/// - 拒む: 文脈にできない面か、その段のシェーダでなければ `End`
/// - 後: クラスの実体を渡さない、直ちの文脈の設定と同じ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn gs_set_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, shader): (ComObject, ComObject)) -> Result<Reply, End> {
    gs_set_shader(ctx, (this, shader, Va::new(0), DataLength(0)))
}

/// ID3D10Device1::GSGetShader。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 結び付けたシェーダの D3D10 の面 (参照を一つ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn gs_get_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let reply = gs_get_shader(ctx, (this, out, Va::new(0), Va::new(0)))?;
    reface(ctx, "ID3D10Device1::GSGetShader", (out.get(), 1), Face::D3d10GeometryShader)?;
    Ok(reply)
}

/// ID3D10Device1::PSSetShader。
///
/// # 契約
/// - 拒む: 文脈にできない面か、その段のシェーダでなければ `End`
/// - 後: クラスの実体を渡さない、直ちの文脈の設定と同じ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn ps_set_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, shader): (ComObject, ComObject)) -> Result<Reply, End> {
    ps_set_shader(ctx, (this, shader, Va::new(0), DataLength(0)))
}

/// ID3D10Device1::PSGetShader。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 結び付けたシェーダの D3D10 の面 (参照を一つ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn ps_get_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let reply = ps_get_shader(ctx, (this, out, Va::new(0), Va::new(0)))?;
    reface(ctx, "ID3D10Device1::PSGetShader", (out.get(), 1), Face::D3d10PixelShader)?;
    Ok(reply)
}

/// ID3D10Device1::VSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 口のバッファの D3D10 の面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn vs_get_constant_buffers10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let (_, _, count, out) = args;
    let reply = vs_get_constant_buffers(ctx, args)?;
    reface(ctx, "ID3D10Device1::VSGetConstantBuffers", (out.get(), count.0), Face::D3d10Buffer)?;
    Ok(reply)
}

/// ID3D10Device1::VSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 口の見え方の D3D10 の面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn vs_get_shader_resources10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let (_, _, count, out) = args;
    let reply = vs_get_shader_resources(ctx, args)?;
    reface(ctx, "ID3D10Device1::VSGetShaderResources", (out.get(), count.0), Face::D3d10ShaderView)?;
    Ok(reply)
}

/// ID3D10Device1::VSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 口の標本の取り方の D3D10 の面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn vs_get_samplers10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let (_, _, count, out) = args;
    let reply = vs_get_samplers(ctx, args)?;
    reface(ctx, "ID3D10Device1::VSGetSamplers", (out.get(), count.0), Face::D3d10Sampler)?;
    Ok(reply)
}

/// ID3D10Device1::GSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 口のバッファの D3D10 の面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn gs_get_constant_buffers10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let (_, _, count, out) = args;
    let reply = gs_get_constant_buffers(ctx, args)?;
    reface(ctx, "ID3D10Device1::GSGetConstantBuffers", (out.get(), count.0), Face::D3d10Buffer)?;
    Ok(reply)
}

/// ID3D10Device1::GSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 口の見え方の D3D10 の面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn gs_get_shader_resources10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let (_, _, count, out) = args;
    let reply = gs_get_shader_resources(ctx, args)?;
    reface(ctx, "ID3D10Device1::GSGetShaderResources", (out.get(), count.0), Face::D3d10ShaderView)?;
    Ok(reply)
}

/// ID3D10Device1::GSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 口の標本の取り方の D3D10 の面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn gs_get_samplers10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let (_, _, count, out) = args;
    let reply = gs_get_samplers(ctx, args)?;
    reface(ctx, "ID3D10Device1::GSGetSamplers", (out.get(), count.0), Face::D3d10Sampler)?;
    Ok(reply)
}

/// ID3D10Device1::PSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 口のバッファの D3D10 の面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ps_get_constant_buffers10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let (_, _, count, out) = args;
    let reply = ps_get_constant_buffers(ctx, args)?;
    reface(ctx, "ID3D10Device1::PSGetConstantBuffers", (out.get(), count.0), Face::D3d10Buffer)?;
    Ok(reply)
}

/// ID3D10Device1::PSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 口の見え方の D3D10 の面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ps_get_shader_resources10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let (_, _, count, out) = args;
    let reply = ps_get_shader_resources(ctx, args)?;
    reface(ctx, "ID3D10Device1::PSGetShaderResources", (out.get(), count.0), Face::D3d10ShaderView)?;
    Ok(reply)
}

/// ID3D10Device1::PSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 口の標本の取り方の D3D10 の面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ps_get_samplers10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let (_, _, count, out) = args;
    let reply = ps_get_samplers(ctx, args)?;
    reface(ctx, "ID3D10Device1::PSGetSamplers", (out.get(), count.0), Face::D3d10Sampler)?;
    Ok(reply)
}

/// ID3D10Device1::IAGetInputLayout。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 頂点の並びの D3D10 の面 (参照を一つ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn ia_get_input_layout10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let reply = ia_get_input_layout(ctx, (this, out))?;
    reface(ctx, "ID3D10Device1::IAGetInputLayout", (out.get(), 1), Face::D3d10Layout)?;
    Ok(reply)
}

/// ID3D10Device1::IAGetVertexBuffers。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 口のバッファの D3D10 の面・歩幅・ずれ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn ia_get_vertex_buffers10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, out, strides, offsets): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    let reply = ia_get_vertex_buffers(ctx, (this, start, count, out, strides, offsets))?;
    reface(ctx, "ID3D10Device1::IAGetVertexBuffers", (out.get(), count.0), Face::D3d10Buffer)?;
    Ok(reply)
}

/// ID3D10Device1::IAGetIndexBuffer。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 番号のバッファの D3D10 の面・形式・ずれ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn ia_get_index_buffer10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out, format, offset): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    let reply = ia_get_index_buffer(ctx, (this, out, format, offset))?;
    reface(ctx, "ID3D10Device1::IAGetIndexBuffer", (out.get(), 1), Face::D3d10Buffer)?;
    Ok(reply)
}

/// ID3D10Device1::OMGetRenderTargets。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 描く先と深さの見え方の D3D10 の面 @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn om_get_render_targets10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, targets, depth): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    let reply = om_get_render_targets(ctx, (this, count, targets, depth))?;
    reface(ctx, "ID3D10Device1::OMGetRenderTargets", (targets.get(), count.0), Face::D3d10TargetView)?;
    reface(ctx, "ID3D10Device1::OMGetRenderTargets", (depth.get(), 1), Face::D3d10DepthView)?;
    Ok(reply)
}

/// ID3D10Device1::OMGetBlendState。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 混ぜ方の状態の D3D10 の面・係数・覆い @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn om_get_blend_state10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, blend, factor, mask): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    let reply = om_get_blend_state(ctx, (this, blend, factor, mask))?;
    reface(ctx, "ID3D10Device1::OMGetBlendState", (blend.get(), 1), Face::D3d10Blend)?;
    Ok(reply)
}

/// ID3D10Device1::OMGetDepthStencilState。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 深さの状態の D3D10 の面と基準の値 @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn om_get_depth_stencil_state10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, depth, reference): (ComObject, Va, Va)) -> Result<Reply, End> {
    let reply = om_get_depth_stencil_state(ctx, (this, depth, reference))?;
    reface(ctx, "ID3D10Device1::OMGetDepthStencilState", (depth.get(), 1), Face::D3d10Depth)?;
    Ok(reply)
}

/// ID3D10Device1::RSGetState。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 塗り方の状態の D3D10 の面か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn rs_get_state10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let reply = rs_get_state(ctx, (this, out))?;
    reface(ctx, "ID3D10Device1::RSGetState", (out.get(), 1), Face::D3d10Raster)?;
    Ok(reply)
}

/// ID3D10Device1::GetPredication。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 条件の D3D10 の面 (参照を一つ増やす) か NULL と、その値 @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_predication10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out, value): (ComObject, Va, Va)) -> Result<Reply, End> {
    let reply = get_predication(ctx, (this, out, value))?;
    reface(ctx, "ID3D10Device1::GetPredication", (out.get(), 1), Face::D3d10Query)?;
    Ok(reply)
}

/// ID3D10Device1::IASetVertexBuffers。
///
/// # 契約
/// - 拒む: 装置でない面、32 個の口の外、読めない番地なら `End`
/// - 後: 機能の段の口の数より後ろの口は捨て、残りを結び付ける @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn ia_set_vertex_buffers10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, buffers, strides, offsets): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    let (_, device) = ctx.dll().device("ID3D10Device1::IASetVertexBuffers", this.0)?;
    let shown = Slots { start: start.0, count: count.0 }.clipped(device.vertex_slots());
    ia_set_vertex_buffers(ctx, (this, start, DataLength(shown), buffers, strides, offsets))
}

/// ID3D10Device1::SOGetTargets。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 口のバッファの D3D10 の面と、ずれ (結び付けた口は渡した値に依らず -1、空の口は 0) @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn so_get_targets10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, out, offsets): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Device1::SOGetTargets";
    let reply = so_get_targets(ctx, (this, count, out))?;
    reface(ctx, API, (out.get(), count.0), Face::D3d10Buffer)?;
    if offsets.get() != 0 {
        let context = ctx.dll().context(API, this.0)?;
        let mut words = Vec::new();
        for at in 0..count.0 {
            let bound = ctx.dll().pipeline(context)?.at(Slot::Stream(at)).is_some();
            words.push(if bound { u32::MAX } else { 0 });
        }
        put_words(ctx, API, offsets, words)?;
    }
    Ok(reply)
}

/// ID3D10Device1::RSSetViewports。
///
/// # 契約
/// - 拒む: 文脈にできない面、16 より多い範囲、測っていない大きさ、読めない番地なら `End`
/// - 後: D3D10_VIEWPORT の整数を float にして、直ちの文脈の設定と同じ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn rs_set_viewports10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, at): (ComObject, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Device1::RSSetViewports";
    let context = ctx.dll().context(API, this.0)?;
    let mut new = list(ctx, API, count.0, at.get())?;
    for words in &mut new {
        *words = from_ten(*words);
    }
    keep_viewports(ctx, API, context, new)
}

/// ID3D10Device1::RSGetViewports。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 今の範囲を D3D10_VIEWPORT で、直ちの文脈の取り出しと同じ数だけ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn rs_get_viewports10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, many, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Device1::RSGetViewports";
    let context = ctx.dll().context(API, this.0)?;
    let mut known = ctx.dll().pipeline(context)?.viewports.clone();
    for words in &mut known {
        *words = to_ten(*words);
    }
    report(ctx, API, &known, (many, out))
}

/// ID3D10Device1::SetTextFilterSize。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 何も覚えない @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DxgiFormat, Va)) -> Result<Reply, End>)]
pub(super) fn check_format_support10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, format, out): (ComObject, DxgiFormat, Va)) -> Result<Reply, End> {
    let (_, device) = ctx.dll().device("ID3D10Device1::CheckFormatSupport", this.0)?;
    let uses = device.ten_support(format.0, support(format.0));
    write_support(ctx, uses, out)
}

/// ID3D10Device1::CheckMultisampleQualityLevels。
///
/// # 契約
/// - 拒む: 装置でないポインタ、書けない出力先なら `End`
/// - 後: D3D10 に無い形は何も書かず E_INVALIDARG。他は ID3D11Device と同じ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DxgiFormat, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn check_multisample_quality_levels10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, format, count, out): (ComObject, DxgiFormat, DataLength, Va)) -> Result<Reply, End> {
    ctx.dll().device("ID3D10Device1::CheckMultisampleQualityLevels", this.0)?;
    if after_ten(format.0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    check_multisample_quality_levels(ctx, (this, format, count, out))
}
