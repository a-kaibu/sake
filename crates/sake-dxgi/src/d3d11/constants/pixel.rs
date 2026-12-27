//! ジオメトリとピクセルの段の定数バッファとサンプラ。
use super::*;

/// ID3D11DeviceContext::GSSetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、読めない番地なら `End`
/// - 後: 形シェーダの口がそのバッファの全体 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_set_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext::GSSetConstantBuffers", Stage::Geometry, args, NO_RANGES)
}

/// ID3D11DeviceContext1::GSSetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、片方だけの範囲、読めない番地なら `End`
/// - 後: 形シェーダの口がそのバッファと範囲 (NULL なら空)。見せられない範囲が一つでもあれば何も変えない @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_set_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext1::GSSetConstantBuffers1", Stage::Geometry, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::GSSetSamplers。
///
/// # 契約
/// - 拒む: 文脈と標本の状態でない、口の外、読めない番地なら `End`
/// - 後: 形シェーダの口がその標本の状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_set_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_samplers(ctx, "ID3D11DeviceContext::GSSetSamplers", Stage::Geometry, args)
}

/// ID3D11DeviceContext::GSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 形シェーダの口のバッファ (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_get_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext::GSGetConstantBuffers", Stage::Geometry, args, NO_RANGES)
}

/// ID3D11DeviceContext1::GSGetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 形シェーダの口のバッファ (参照を一つずつ増やす) か NULL と、見せる範囲を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_get_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext1::GSGetConstantBuffers1", Stage::Geometry, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::GSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 形シェーダの口の標本の状態 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn gs_get_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_samplers(ctx, "ID3D11DeviceContext::GSGetSamplers", Stage::Geometry, args)
}

/// ID3D11DeviceContext::PSSetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、読めない番地なら `End`
/// - 後: 画素シェーダの口がそのバッファの全体 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_set_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext::PSSetConstantBuffers", Stage::Pixel, args, NO_RANGES)
}

/// ID3D11DeviceContext1::PSSetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、片方だけの範囲、読めない番地なら `End`
/// - 後: 画素シェーダの口がそのバッファと範囲 (NULL なら空)。見せられない範囲が一つでもあれば何も変えない @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_set_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext1::PSSetConstantBuffers1", Stage::Pixel, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::PSSetSamplers。
///
/// # 契約
/// - 拒む: 文脈と標本の状態でない、口の外、読めない番地なら `End`
/// - 後: 画素シェーダの口がその標本の状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_set_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_samplers(ctx, "ID3D11DeviceContext::PSSetSamplers", Stage::Pixel, args)
}

/// ID3D11DeviceContext::PSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 画素シェーダの口のバッファ (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_get_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext::PSGetConstantBuffers", Stage::Pixel, args, NO_RANGES)
}

/// ID3D11DeviceContext1::PSGetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 画素シェーダの口のバッファ (参照を一つずつ増やす) か NULL と、見せる範囲を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_get_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext1::PSGetConstantBuffers1", Stage::Pixel, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::PSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 画素シェーダの口の標本の状態 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn ps_get_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_samplers(ctx, "ID3D11DeviceContext::PSGetSamplers", Stage::Pixel, args)
}
