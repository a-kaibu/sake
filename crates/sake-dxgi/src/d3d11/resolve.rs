//! 標本の多い面を、一つの標本の面へまとめる方法 (ResolveSubresource)。
//!
//! 標本の多い面は一画素ごとに塗るだけで (三角形は描けない)、一画素の標本は全て同じ値になる。だから中身は一画素に一つだけ持ち、まとめるときに
//! 四つの同じ値の平均を取る。

use sake_d3d11_core::copy::resolves;
use sake_d3d11_core::mips::grid;
use sake_d3d11_core::resource::Shape;
use super::store;
use super::command::{Command, submit};
use sake_d3d11_core::lives::Id;
use crate::d3d11::cases::D3d11Case;
use crate::dxgi::Dxgi;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DxgiFormat, Index};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_raster::texel::shrink::{Source, settled};

/// ID3D11DeviceContext::ResolveSubresource。
///
/// # 契約
/// - 拒む: 文脈と資源でない、2D でない資源なら `End`
/// - 後: まとめられる組なら、写し先の番の全ての画素が、写し元の番の同じ位置 (外は端) の標本の平均 (標本が一つの写し元はバイトのまま)。まとめられない形・使い方・標本の多い写し先・同じ資源と、無い番は何も変えない @test(sake::guests d3d11resolve::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index, ComObject, Index, DxgiFormat)) -> Result<Reply, End>)]
pub(super) fn resolve_subresource(ctx: &mut Ctx<'_, '_, Dxgi>, (this, to, to_sub, from, from_sub, format): (ComObject, ComObject, Index, ComObject, Index, DxgiFormat)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::ResolveSubresource";
    if ctx.dll().drops(API, this.0)? {
        return Ok(Reply::Return(0));
    }
    let context = ctx.dll().context(API, this.0)?;
    let dxgi = ctx.dll();
    let ((to, target), (from, source)) = (dxgi.resource(API, to.0)?, dxgi.resource(API, from.0)?);
    if target.shape != Shape::Plane || source.shape != Shape::Plane {
        return Err(unsupported(API, D3d11Case::ResolveShape));
    }
    let fits = target.part(to_sub.0).zip(source.part(from_sub.0)).is_some() && to != from && resolves(target, source, format.0);
    if fits {
        submit(ctx, API, context, Command::Resolve { to, to_sub: to_sub.0, from, from_sub: from_sub.0, format: format.0 })?;
    }
    Ok(Reply::Return(0))
}

/// 資源 `from` の番の標本の平均を、資源 `to` の番へ書く。
///
/// # 契約
/// - 前: まとめられる組 @caller
/// - 拒む: 番が無いか、中身の外なら内部の不変条件の違反
/// - 後: 写し先の番の全ての画素が、写し元の番の同じ位置の標本の平均 @test(sake::guests d3d11resolve::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番はどの値でも (無い番は拒む)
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
