//! 段ごとの Direct3D 10 のシェーダ・定数・資源・サンプラ。
use super::*;

/// ID3D10Device1::VSSetShader。
///
/// # 契約
/// - 拒む: 文脈にできない面か、その段のシェーダでなければ `End`
/// - 後: クラスの実体を渡さない、直ちの文脈の設定と同じ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_set_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, shader): (ComObject, ComObject)) -> Result<Reply, End> {
    vs_set_shader(ctx, (this, shader, Va::new(0), DataLength(0)))
}

/// ID3D10Device1::VSGetShader。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 結び付けたシェーダの D3D10 の面 (参照を一つ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_get_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let reply = vs_get_shader(ctx, (this, out, Va::new(0), Va::new(0)))?;
    reface(ctx, "ID3D10Device1::VSGetShader", (out.get(), 1), Face::D3d10VertexShader)?;
    Ok(reply)
}

/// ID3D10Device1::GSSetShader。
///
/// # 契約
/// - 拒む: 文脈にできない面か、その段のシェーダでなければ `End`
/// - 後: クラスの実体を渡さない、直ちの文脈の設定と同じ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_set_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, shader): (ComObject, ComObject)) -> Result<Reply, End> {
    gs_set_shader(ctx, (this, shader, Va::new(0), DataLength(0)))
}

/// ID3D10Device1::GSGetShader。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 結び付けたシェーダの D3D10 の面 (参照を一つ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_get_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let reply = gs_get_shader(ctx, (this, out, Va::new(0), Va::new(0)))?;
    reface(ctx, "ID3D10Device1::GSGetShader", (out.get(), 1), Face::D3d10GeometryShader)?;
    Ok(reply)
}

/// ID3D10Device1::PSSetShader。
///
/// # 契約
/// - 拒む: 文脈にできない面か、その段のシェーダでなければ `End`
/// - 後: クラスの実体を渡さない、直ちの文脈の設定と同じ @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_set_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, shader): (ComObject, ComObject)) -> Result<Reply, End> {
    ps_set_shader(ctx, (this, shader, Va::new(0), DataLength(0)))
}

/// ID3D10Device1::PSGetShader。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 結び付けたシェーダの D3D10 の面 (参照を一つ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_get_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let reply = ps_get_shader(ctx, (this, out, Va::new(0), Va::new(0)))?;
    reface(ctx, "ID3D10Device1::PSGetShader", (out.get(), 1), Face::D3d10PixelShader)?;
    Ok(reply)
}

/// ID3D10Device1::VSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈にできない面か、書けない出力先なら `End`
/// - 後: 口のバッファの D3D10 の面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_get_constant_buffers10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_get_shader_resources10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_get_samplers10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_get_constant_buffers10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_get_shader_resources10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_get_samplers10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_get_constant_buffers10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_get_shader_resources10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_get_samplers10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let (_, _, count, out) = args;
    let reply = ps_get_samplers(ctx, args)?;
    reface(ctx, "ID3D10Device1::PSGetSamplers", (out.get(), count.0), Face::D3d10Sampler)?;
    Ok(reply)
}
