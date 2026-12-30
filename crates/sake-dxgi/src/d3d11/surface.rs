//! 資源の IDXGISurface2 の面の、元の資源 (GetResource)。説明と写しは [`sake_d3d11_core::object::binding`] にある。

use sake::end::End;
use sake::guest::Va;
use sake::win::args::ComObject;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use crate::dxgi::object::{hand_out, put};
use crate::dxgi::Dxgi;
use sake::win::ole32::com::S_OK;

/// IDXGISurface2::GetResource — 面の資源の、`iid` に答える面と、面の番を書く。
///
/// # 契約
/// - 拒む: 資源でない、測っていない IID、書けない出力先なら `End`
/// - 後: 答えれば番 0 を書いて S_OK。答えない IID は番を書かず、NULL を書いて E_NOINTERFACE @test(sake::guests dxgisurface::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_resource(ctx: &mut Ctx<'_, '_, Dxgi>, (this, iid, out, index): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGISurface2::GetResource";
    let id = ctx.dll().resource(API, this.0)?.0;
    let reply = hand_out(ctx, API, id, (iid, out))?;
    if matches!(reply, Reply::Return(S_OK)) {
        put(ctx, API, index.get(), &0u32.to_le_bytes())?;
    }
    Ok(reply)
}
