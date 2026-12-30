//! 縮小した段を作る方法 (GenerateMips)。
//!
//! 画素の平均は `sake_raster::texel::shrink`。ここは、見え方から縮める番を選んで中身を読み書きする。

use sake_raster::texel::shrink::halved;
use super::store;
use sake_d3d11_core::mips::grid;
use crate::dxgi::Dxgi;
use sake_d3d11_core::lives::Id;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;

/// 資源 `id` の番 `to` を、一つ前の番を縮めて作る。
///
/// # 契約
/// - 拒む: 番が無いか、中身の外なら内部の不変条件の違反
/// - 後: 番 `to` が縮めた中身 @test(sake::guests d3d11mips::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, u32, u32, bool) -> Result<(), End>)]
pub(super) fn shrink(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, format: u32, to: u32, volume: bool) -> Result<(), End> {
    let outside = || state("縮める段の番");
    let resource = ctx.dll().resource_of(id)?;
    let from = to.checked_sub(1).ok_or_else(outside)?;
    let (from, to) = resource.part(from).zip(resource.part(to)).ok_or_else(outside)?;
    let [_, _, deep] = from.level.size;
    let len = from.level.bytes(deep).ok_or_else(outside)?;
    let texels = store::read(ctx, id, from.offset, len)?;
    let made = halved(format, &texels, (grid(from.level), grid(to.level)), volume).ok_or_else(outside)?;
    store::write(ctx, id, to.offset, &made)
}
