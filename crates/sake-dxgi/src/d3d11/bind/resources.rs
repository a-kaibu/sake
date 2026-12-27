//! 段ごとのシェーダの資源の口。
use super::*;

/// 段 `stage` のシェーダの資源を結び付ける。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地なら `End`
/// - 後: 口がその見え方。描く先か深さに結び付けた番を見る見え方の口は空 @test(sake::guests d3d11use::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Stage, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn set_resources(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, stage: Stage, (this, start, count, list): (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    within(api, RESOURCES, (start.0, count.0))?;
    for (slot, this) in (start.0..RESOURCES).zip(pointers(ctx, api, list.get(), count.0)?) {
        let dxgi = ctx.dll();
        let pipeline = dxgi.pipeline(context)?;
        let new = match chosen(dxgi, api, this, Role::Shader)? {
            Some((id, view)) if pipeline.readable(|id| dxgi.view_of(id), &view).map_err(unseen)? => Some(id),
            Some(_) | None => None,
        };
        attach(ctx, context, Slot::Resource(stage, slot), new)?;
    }
    Ok(Reply::Return(0))
}

/// 段 `stage` のシェーダの資源を書く。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 口の見え方 (参照を一つずつ増やす) か NULL を並べて書く @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Stage, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn get_resources(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, stage: Stage, (this, start, count, out): (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    within(api, RESOURCES, (start.0, count.0))?;
    spread(ctx, api, context, (out.get(), count.0), |at| Slot::Resource(stage, Slots { start: start.0, count: 0 }.nth(at)))?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::VSSetShaderResources。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地なら `End`
/// - 後: 頂点シェーダの口がその見え方。描く先に結び付けた番を見る見え方は NULL になる @test(sake::guests d3d11use::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_set_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_resources(ctx, "ID3D11DeviceContext::VSSetShaderResources", Stage::Vertex, args)
}

/// ID3D11DeviceContext::HSSetShaderResources。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地なら `End`
/// - 後: 外殻シェーダの口がその見え方。描く先に結び付けた番を見る見え方は NULL になる @test(sake::guests d3d11state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn hs_set_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_resources(ctx, "ID3D11DeviceContext::HSSetShaderResources", Stage::Hull, args)
}

/// ID3D11DeviceContext::DSSetShaderResources。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地なら `End`
/// - 後: 領域シェーダの口がその見え方。描く先に結び付けた番を見る見え方は NULL になる @test(sake::guests d3d11state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ds_set_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_resources(ctx, "ID3D11DeviceContext::DSSetShaderResources", Stage::Domain, args)
}

/// ID3D11DeviceContext::GSSetShaderResources。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地なら `End`
/// - 後: 形のシェーダの口がその見え方。描く先に結び付けた番を見る見え方は NULL になる @test(sake::guests d3d11use::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_set_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_resources(ctx, "ID3D11DeviceContext::GSSetShaderResources", Stage::Geometry, args)
}

/// ID3D11DeviceContext::PSSetShaderResources。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地なら `End`
/// - 後: 画素シェーダの口がその見え方。描く先に結び付けた番を見る見え方は NULL になる @test(sake::guests d3d11use::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_set_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_resources(ctx, "ID3D11DeviceContext::PSSetShaderResources", Stage::Pixel, args)
}

/// ID3D11DeviceContext::VSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 頂点シェーダの口の見え方 (参照を一つ増やす) か NULL を並べて書く @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_get_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_resources(ctx, "ID3D11DeviceContext::VSGetShaderResources", Stage::Vertex, args)
}

/// ID3D11DeviceContext::HSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 外殻シェーダの口の見え方 (参照を一つ増やす) か NULL を並べて書く @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn hs_get_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_resources(ctx, "ID3D11DeviceContext::HSGetShaderResources", Stage::Hull, args)
}

/// ID3D11DeviceContext::DSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 領域シェーダの口の見え方 (参照を一つ増やす) か NULL を並べて書く @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ds_get_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_resources(ctx, "ID3D11DeviceContext::DSGetShaderResources", Stage::Domain, args)
}

/// ID3D11DeviceContext::GSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 形のシェーダの口の見え方 (参照を一つ増やす) か NULL を並べて書く @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_get_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_resources(ctx, "ID3D11DeviceContext::GSGetShaderResources", Stage::Geometry, args)
}

/// ID3D11DeviceContext::PSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 画素シェーダの口の見え方 (参照を一つ増やす) か NULL を並べて書く @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_get_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_resources(ctx, "ID3D11DeviceContext::PSGetShaderResources", Stage::Pixel, args)
}

/// ID3D11DeviceContext::CSSetShaderResources。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、口の外、読めない番地なら `End`
/// - 後: 計算シェーダの口がその見え方。描く先に結び付けた番を見る見え方は NULL になる @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn cs_set_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_resources(ctx, "ID3D11DeviceContext::CSSetShaderResources", Stage::Compute, args)
}

/// ID3D11DeviceContext::CSGetShaderResources。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 計算シェーダの口の見え方 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn cs_get_shader_resources(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_resources(ctx, "ID3D11DeviceContext::CSGetShaderResources", Stage::Compute, args)
}
