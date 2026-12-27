//! コンピュートの段の定数バッファとサンプラ。
use super::*;

/// ID3D11DeviceContext::CSSetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、読めない番地なら `End`
/// - 後: 計算シェーダの口がそのバッファの全体 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn cs_set_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext::CSSetConstantBuffers", Stage::Compute, args, NO_RANGES)
}

/// ID3D11DeviceContext1::CSSetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、片方だけの範囲、読めない番地なら `End`
/// - 後: 計算シェーダの口がそのバッファと範囲 (NULL なら空)。見せられない範囲が一つでもあれば何も変えない @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn cs_set_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext1::CSSetConstantBuffers1", Stage::Compute, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::CSSetSamplers。
///
/// # 契約
/// - 拒む: 文脈と標本の状態でない、口の外、読めない番地なら `End`
/// - 後: 計算シェーダの口がその標本の状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn cs_set_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_samplers(ctx, "ID3D11DeviceContext::CSSetSamplers", Stage::Compute, args)
}

/// ID3D11DeviceContext::CSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 計算シェーダの口のバッファ (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn cs_get_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext::CSGetConstantBuffers", Stage::Compute, args, NO_RANGES)
}

/// ID3D11DeviceContext1::CSGetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 計算シェーダの口のバッファ (参照を一つずつ増やす) か NULL と、見せる範囲を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn cs_get_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext1::CSGetConstantBuffers1", Stage::Compute, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::CSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 計算シェーダの口の標本の状態 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn cs_get_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_samplers(ctx, "ID3D11DeviceContext::CSGetSamplers", Stage::Compute, args)
}
