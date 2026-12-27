//! 段ごとのシェーダの結び付けと取り出し。
use super::*;

/// 段 `stage` のシェーダを結び付ける。
///
/// # 契約
/// - 拒む: 文脈でない、段の違うシェーダ、クラスの実体なら `End`
/// - 後: 段の口がシェーダ (NULL なら空) @test(sake::guests d3d11shader::the_default_host_matches_windows) @test(sake::guests d3d11state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Stage, (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn set(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, stage: Stage, (this, shader, _, many): (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    if many.0 != 0 {
        return Err(unsupported(api, D3d11Case::ClassLinkage));
    }
    let new = if shader.0 == 0 {
        None
    } else {
        let id = ctx.dll().id(api, shader.0)?;
        if !matches!(ctx.dll().object(id)?.kind, Kind::Child(Child::Shader(ref of)) if of.stage == stage) {
            return Err(unsupported(api, D3d11Case::NotShader));
        }
        Some(id)
    };
    attach(ctx, context, Slot::Shader(stage), new)?;
    Ok(Reply::Return(0))
}

/// 段 `stage` のシェーダを書く。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: シェーダの主な面 (参照を一つ増やす) か NULL を書き、数の番地があれば 0 を書く。クラスの実体の並びには触らない @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Stage, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, stage: Stage, (this, out, _, many): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    crate::d3d11::bind::hand(ctx, api, context, Slot::Shader(stage), out.get())?;
    if many.get() != 0 {
        put(ctx, api, many.get(), &0u32.to_le_bytes())?;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::VSSetShader。
///
/// # 契約
/// - 拒む: 文脈でない、段の違うシェーダ、クラスの実体なら `End`
/// - 後: 頂点シェーダの口がシェーダ (NULL なら空) @test(sake::guests d3d11shader::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_set_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "ID3D11DeviceContext::VSSetShader", Stage::Vertex, args)
}

/// ID3D11DeviceContext::HSSetShader。
///
/// # 契約
/// - 拒む: 文脈でない、段の違うシェーダ、クラスの実体なら `End`
/// - 後: 外殻シェーダの口がシェーダ (NULL なら空) @test(sake::guests d3d11state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn hs_set_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "ID3D11DeviceContext::HSSetShader", Stage::Hull, args)
}

/// ID3D11DeviceContext::DSSetShader。
///
/// # 契約
/// - 拒む: 文脈でない、段の違うシェーダ、クラスの実体なら `End`
/// - 後: 領域シェーダの口がシェーダ (NULL なら空) @test(sake::guests d3d11state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ds_set_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "ID3D11DeviceContext::DSSetShader", Stage::Domain, args)
}

/// ID3D11DeviceContext::GSSetShader。
///
/// # 契約
/// - 拒む: 文脈でない、段の違うシェーダ、クラスの実体なら `End`
/// - 後: 形のシェーダの口がシェーダ (NULL なら空) @test(sake::guests d3d11state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_set_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "ID3D11DeviceContext::GSSetShader", Stage::Geometry, args)
}

/// ID3D11DeviceContext::PSSetShader。
///
/// # 契約
/// - 拒む: 文脈でない、段の違うシェーダ、クラスの実体なら `End`
/// - 後: 画素シェーダの口がシェーダ (NULL なら空) @test(sake::guests d3d11shader::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_set_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "ID3D11DeviceContext::PSSetShader", Stage::Pixel, args)
}

/// ID3D11DeviceContext::CSSetShader。
///
/// # 契約
/// - 拒む: 文脈でない、段の違うシェーダ、クラスの実体なら `End`
/// - 後: 計算シェーダの口がシェーダ (NULL なら空) @test(sake::guests d3d11stages::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn cs_set_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "ID3D11DeviceContext::CSSetShader", Stage::Compute, args)
}

/// ID3D11DeviceContext::VSGetShader。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 結び付けた頂点シェーダを書く @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_get_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    get(ctx, "ID3D11DeviceContext::VSGetShader", Stage::Vertex, args)
}

/// ID3D11DeviceContext::PSGetShader。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 結び付けた画素シェーダを書く @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_get_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    get(ctx, "ID3D11DeviceContext::PSGetShader", Stage::Pixel, args)
}

/// ID3D11DeviceContext::HSGetShader。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 結び付けた外殻シェーダを書く @test(sake::guests d3d11stages::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn hs_get_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    get(ctx, "ID3D11DeviceContext::HSGetShader", Stage::Hull, args)
}

/// ID3D11DeviceContext::DSGetShader。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 結び付けた領域シェーダを書く @test(sake::guests d3d11stages::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ds_get_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    get(ctx, "ID3D11DeviceContext::DSGetShader", Stage::Domain, args)
}

/// ID3D11DeviceContext::GSGetShader。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 結び付けた形のシェーダを書く @test(sake::guests d3d11stages::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_get_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    get(ctx, "ID3D11DeviceContext::GSGetShader", Stage::Geometry, args)
}

/// ID3D11DeviceContext::CSGetShader。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 結び付けた計算シェーダを書く @test(sake::guests d3d11stages::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn cs_get_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    get(ctx, "ID3D11DeviceContext::CSGetShader", Stage::Compute, args)
}

/// ID3D11DeviceContext::IASetInputLayout。
///
/// # 契約
/// - 拒む: 文脈と頂点の並びでなければ `End`
/// - 後: 頂点の並びの口がその物 (NULL なら空) @test(sake::guests d3d11shader::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ia_set_input_layout(ctx: &mut Ctx<'_, '_, Dxgi>, (this, layout): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::IASetInputLayout";
    let context = ctx.dll().context(API, this.0)?;
    let new = if layout.0 == 0 { None } else { Some(ctx.dll().id(API, layout.0)?) };
    if let Some(id) = new
        && !matches!(ctx.dll().object(id)?.kind, Kind::Child(Child::Layout(_)))
    {
        return Err(unsupported(API, D3d11Case::NotShader));
    }
    attach(ctx, context, Slot::Layout, new)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::IAGetInputLayout。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 結び付けた並びの主な面 (参照を一つ増やす) か NULL を書く @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ia_get_input_layout(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::IAGetInputLayout";
    let context = ctx.dll().context(API, this.0)?;
    crate::d3d11::bind::hand(ctx, API, context, Slot::Layout, out.get())?;
    Ok(Reply::Return(0))
}
