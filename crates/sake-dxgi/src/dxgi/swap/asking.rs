//! スワップチェーンに尋ねる方法と窓の関係。
use super::*;

/// IDXGISwapChain::GetBuffer。
///
/// # 契約
/// - 拒む: 鎖でない、二枚目からの裏の面、測っていない IID、書けない出力先なら `End`
/// - 後: 0 番は裏の面の、`iid` に答える面で S_OK。答えなければ E_NOINTERFACE、番号が数より大きければ DXGI_ERROR_INVALID_CALL で、どちらも NULL を書く @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn get_buffer(ctx: &mut Ctx<'_, '_, Dxgi>, (this, index, iid, out): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISwapChain::GetBuffer";
    let (id, chain) = ctx.dll().chain(API, this.0)?;
    let [.., buffers, _, _, _, _] = chain.desc;
    if index.0 >= buffers {
        return refuse(ctx, API, out.get(), INVALID_CALL);
    }
    if index.0 != 0 {
        return Err(unsupported(API, DxgiCase::LaterBuffer));
    }
    let buffer = ctx.dll().kept(id)?;
    hand_out(ctx, API, buffer, (iid, out))
}
