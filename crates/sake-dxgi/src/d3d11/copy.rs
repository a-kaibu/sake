//! 資源の中身を写す方法 (UpdateSubresource・CopySubresourceRegion・CopyResource と、旗の付いた UpdateSubresource1・CopySubresourceRegion1) と、捨てる方法 (Discard*)。
//!
//! 実機 (guest/d3d11use.golden): 空か逆さの箱、無い番、仲間でない形、寸法の違う資源への呼び出しは何も変えない。
//! 写し先か写し元の外へ出る箱は装置を外すので、ここでは止める。同じ資源の重なる範囲は、写す前の中身を写す。

use sake_d3d11_core::copy::{Region, lines};
use sake_d3d11_core::resource::Part;
use super::store;
use sake_d3d11_core::unit::Unit;
use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::object::binding::{self, Rows};
use sake_winapi::guest::Guest;
use crate::dxgi::object::ended;
use sake::win::state;

/// 資源 `id` の番 `part` の範囲を、詰めた行の並びに読む。
///
/// # 契約
/// - 前: 範囲は段の中 @caller
/// - 拒む: 資源でないか、中身の外なら内部の不変条件の違反
/// - 後: 面・行の順に詰めたバイト列 @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Part, Region) -> Result<Vec<u8>, End>)]
pub(super) fn extract(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, part: Part, region: Region) -> Result<Vec<u8>, End> {
    let (starts, len) = lines(ctx.dll().resource_of(id)?.unit, part, region).ok_or(state("資源の範囲の位置"))?;
    let mut all = Vec::new();
    for start in starts {
        all.extend_from_slice(&store::read(ctx, id, start, len)?);
    }
    Ok(all)
}

/// 詰めた行の並び `bytes` を、資源 `id` の番 `part` の範囲へ書く。
///
/// # 契約
/// - 前: 範囲は段の中で、`bytes` は範囲の行の全て @caller
/// - 拒む: 資源でないか、中身の外なら内部の不変条件の違反
/// - 後: 範囲の画素が `bytes` @test(sake::guests d3d11use::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Part, Region, &[u8]) -> Result<(), End>)]
pub(super) fn scatter(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, part: Part, region: Region, bytes: &[u8]) -> Result<(), End> {
    let (starts, len) = lines(ctx.dll().resource_of(id)?.unit, part, region).ok_or(state("資源の範囲の位置"))?;
    let len = usize::try_from(len).map_err(|_| state("資源の行の長さ"))?;
    for (start, row) in starts.into_iter().zip(bytes.chunks(len.max(1))) {
        store::write(ctx, id, start, row)?;
    }
    Ok(())
}

/// ゲストの行の並びの画素を、詰めた行の並びに読む ([`binding::gather`])。
pub(super) fn gather(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, unit: Unit, size: [u32; 3], rows: Rows) -> Result<Vec<u8>, End> {
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    binding::gather(&mut Guest::new(env, process), unit, size, rows).map_err(|halt| ended(api, halt))
}

/// ゲストの D3D11_BOX (NULL なら `whole` の全体) を読む ([`binding::read_box`])。
pub(super) fn read_box(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, corners: Va, whole: [u32; 3]) -> Result<Option<Region>, End> {
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    binding::read_box(&mut Guest::new(env, process), sake_winapi::guest::Va::new(corners.get()), whole).map_err(|halt| ended(api, halt))
}
