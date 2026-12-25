//! 標本の多い面を、一つの標本の面へまとめる方法 (ResolveSubresource)。
//!
//! 標本の多い面は一画素ごとに塗るだけで (三角形は描けない)、一画素の標本は全て同じ値になる。だから中身は一画素に一つだけ持ち、まとめるときに
//! 四つの同じ値の平均を取る。

use sake_d3d11_core::formats::support;
use super::resource::Resource;
use sake_d3d11_core::resource::{Shape, Usage};
use super::shrink::grid;
use super::store;
use sake_d3d11_core::unit::family;
use crate::d3d11::cases::D3d11Case;
use crate::dxgi::Dxgi;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DxgiFormat, Index};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_raster::texel::shrink::{Source, settled};

/// D3D11_FORMAT_SUPPORT_MULTISAMPLE_RESOLVE。
const RESOLVES: u32 = 0x4_0000;

/// 資源 `from` を `to` へ、形 `format` としてまとめられるか。
///
/// # 契約
/// - 後: まとめられる形で、両方の資源と同じ仲間で、写し先が DEFAULT の一つの標本の面なら真 @test(sake::guests d3d11resolve::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn resolves(to: &Resource, from: &Resource, format: u32) -> bool {
    let group = family(format);
    support(format) & RESOLVES != 0 && family(to.format) == group && family(from.format) == group && to.usage == Usage::Default && to.samples == 1
}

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
    let dxgi = ctx.dll();
    dxgi.context(API, this.0)?;
    let ((to, target), (from, source)) = (dxgi.resource(API, to.0)?, dxgi.resource(API, from.0)?);
    if target.shape != Shape::Plane || source.shape != Shape::Plane {
        return Err(unsupported(API, D3d11Case::ResolveShape));
    }
    let parts = target.part(to_sub.0).zip(source.part(from_sub.0)).filter(|_| to != from && resolves(target, source, format.0));
    let samples = if source.samples == 1 { Source::Single } else { Source::Quad };
    let Some((into, part)) = parts else {
        return Ok(Reply::Return(0));
    };
    let texels = store::read(ctx, from, part.offset, part.level.slice)?;
    let made = settled(format.0, samples, &texels, (grid(part.level), grid(into.level))).ok_or(state("まとめる面の画素"))?;
    store::write(ctx, to, into.offset, &made)?;
    Ok(Reply::Return(0))
}
