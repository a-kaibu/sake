//! 標本の多い面を、一つの標本の面へまとめる方法 (ResolveSubresource)。
//!
//! 標本の多い面は一画素ごとに塗るだけで (三角形は描けない)、一画素の標本は全て同じ値になる。だから中身は一画素に一つだけ持ち、まとめるときに
//! 四つの同じ値の平均を取る。

use sake_d3d11_core::mips::grid;
use super::store;
use sake_d3d11_core::lives::Id;
use crate::dxgi::Dxgi;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_raster::texel::shrink::{Source, settled};

/// 資源 `from` の番の標本の平均を、資源 `to` の番へ書く。
///
/// # 契約
/// - 前: まとめられる組 @caller
/// - 拒む: 番が無いか、中身の外なら内部の不変条件の違反
/// - 後: 写し先の番の全ての画素が、写し元の番の同じ位置の標本の平均 @test(sake::guests d3d11resolve::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (Id, u32), (Id, u32), u32) -> Result<(), End>)]
pub(super) fn resolve(ctx: &mut Ctx<'_, '_, Dxgi>, (to, to_sub): (Id, u32), (from, from_sub): (Id, u32), format: u32) -> Result<(), End> {
    let gone = || state("まとめる面の番");
    let target = ctx.dll().resource_of(to)?;
    let source = ctx.dll().resource_of(from)?;
    let samples = if source.samples == 1 { Source::Single } else { Source::Quad };
    let (into, part) = target.part(to_sub).zip(source.part(from_sub)).ok_or_else(gone)?;
    let texels = store::read(ctx, from, part.offset, part.level.slice)?;
    let made = settled(format, samples, &texels, (grid(part.level), grid(into.level))).ok_or(state("まとめる面の画素"))?;
    store::write(ctx, to, into.offset, &made)
}
