//! 頂点・ハル・ドメインの段の定数バッファとサンプラ。
use super::*;

/// ID3D11DeviceContext::VSSetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、読めない番地なら `End`
/// - 後: 頂点シェーダの口がそのバッファの全体 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_set_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext::VSSetConstantBuffers", Stage::Vertex, args, NO_RANGES)
}

/// ID3D11DeviceContext1::VSSetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、片方だけの範囲、読めない番地なら `End`
/// - 後: 頂点シェーダの口がそのバッファと範囲 (NULL なら空)。見せられない範囲が一つでもあれば何も変えない @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_set_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext1::VSSetConstantBuffers1", Stage::Vertex, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::VSSetSamplers。
///
/// # 契約
/// - 拒む: 文脈と標本の状態でない、口の外、読めない番地なら `End`
/// - 後: 頂点シェーダの口がその標本の状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_set_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_samplers(ctx, "ID3D11DeviceContext::VSSetSamplers", Stage::Vertex, args)
}

/// ID3D11DeviceContext::VSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 頂点シェーダの口のバッファ (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_get_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext::VSGetConstantBuffers", Stage::Vertex, args, NO_RANGES)
}

/// ID3D11DeviceContext1::VSGetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 頂点シェーダの口のバッファ (参照を一つずつ増やす) か NULL と、見せる範囲を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_get_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext1::VSGetConstantBuffers1", Stage::Vertex, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::VSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 頂点シェーダの口の標本の状態 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn vs_get_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_samplers(ctx, "ID3D11DeviceContext::VSGetSamplers", Stage::Vertex, args)
}

/// ID3D11DeviceContext::HSSetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、読めない番地なら `End`
/// - 後: 外殻シェーダの口がそのバッファの全体 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn hs_set_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext::HSSetConstantBuffers", Stage::Hull, args, NO_RANGES)
}

/// ID3D11DeviceContext1::HSSetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、片方だけの範囲、読めない番地なら `End`
/// - 後: 外殻シェーダの口がそのバッファと範囲 (NULL なら空)。見せられない範囲が一つでもあれば何も変えない @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn hs_set_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext1::HSSetConstantBuffers1", Stage::Hull, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::HSSetSamplers。
///
/// # 契約
/// - 拒む: 文脈と標本の状態でない、口の外、読めない番地なら `End`
/// - 後: 外殻シェーダの口がその標本の状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn hs_set_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_samplers(ctx, "ID3D11DeviceContext::HSSetSamplers", Stage::Hull, args)
}

/// ID3D11DeviceContext::HSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 外殻シェーダの口のバッファ (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn hs_get_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext::HSGetConstantBuffers", Stage::Hull, args, NO_RANGES)
}

/// ID3D11DeviceContext1::HSGetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 外殻シェーダの口のバッファ (参照を一つずつ増やす) か NULL と、見せる範囲を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn hs_get_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext1::HSGetConstantBuffers1", Stage::Hull, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::HSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 外殻シェーダの口の標本の状態 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn hs_get_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_samplers(ctx, "ID3D11DeviceContext::HSGetSamplers", Stage::Hull, args)
}

/// ID3D11DeviceContext::DSSetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、読めない番地なら `End`
/// - 後: 領域シェーダの口がそのバッファの全体 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ds_set_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext::DSSetConstantBuffers", Stage::Domain, args, NO_RANGES)
}

/// ID3D11DeviceContext1::DSSetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、片方だけの範囲、読めない番地なら `End`
/// - 後: 領域シェーダの口がそのバッファと範囲 (NULL なら空)。見せられない範囲が一つでもあれば何も変えない @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ds_set_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext1::DSSetConstantBuffers1", Stage::Domain, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::DSSetSamplers。
///
/// # 契約
/// - 拒む: 文脈と標本の状態でない、口の外、読めない番地なら `End`
/// - 後: 領域シェーダの口がその標本の状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ds_set_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_samplers(ctx, "ID3D11DeviceContext::DSSetSamplers", Stage::Domain, args)
}

/// ID3D11DeviceContext::DSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 領域シェーダの口のバッファ (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ds_get_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext::DSGetConstantBuffers", Stage::Domain, args, NO_RANGES)
}

/// ID3D11DeviceContext1::DSGetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 領域シェーダの口のバッファ (参照を一つずつ増やす) か NULL と、見せる範囲を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ds_get_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext1::DSGetConstantBuffers1", Stage::Domain, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::DSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 領域シェーダの口の標本の状態 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ds_get_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_samplers(ctx, "ID3D11DeviceContext::DSGetSamplers", Stage::Domain, args)
}
