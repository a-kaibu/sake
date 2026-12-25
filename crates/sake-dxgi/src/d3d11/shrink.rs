//! 縮小した段を作る方法 (GenerateMips)。
//!
//! 画素の平均は `sake_raster::texel::shrink`。ここは、見え方から縮める番を選んで中身を読み書きする。

use sake_raster::texel::fields;
use sake_raster::texel::shrink::{Grid, halved};
use sake_d3d11_core::describe::AUTOGEN;
use sake_d3d11_core::formats::support;
use sake_d3d11_core::resource::MISC_MIPS;
use super::store;
use sake_d3d11_core::layout::Level;
use sake_d3d11_core::view::{Dimension, Role};
use crate::d3d11::cases::D3d11Case;
use crate::dxgi::Dxgi;
use crate::dxgi::object::Id;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::state;

/// 見える段の数 `levels` の枚 `slice` の段 `level` の、資源の中の番。
///
/// # 契約
/// - 拒む: 資源の段の数 `all` の枚の最初の段になる番と、あふれる番は `None`
/// - 後: `slice * levels + level` @kani(d3d11_mip_step)
///
/// 篩型で絞らない: 番号はどの値でも (あふれる番も拒む)
pub(super) fn step(all: u32, levels: u32, (slice, level): (u32, u32)) -> Option<u32> {
    let to = slice.checked_mul(levels)?.checked_add(level)?;
    (to.checked_rem(all)? != 0).then_some(to)
}

/// 見え方の段 `mips` と枚 `slices` (最初と数) から、縮める先の番 (元はその一つ前の番) を作る順に並べる。
///
/// # 契約
/// - 拒む: 先が、段の数 `all` の資源の枚の最初の段になる番があれば `None` (実機は一つ前の番の 1 画素の段の外の記憶を読む)
/// - 後: 実機は枚と段の終わりに数を使い、番を見える段の数の倍数で数える。最初の枚から枚の数の手前までの、最初の段の次から段の数の手前まで @test(sake::guests d3d11mips::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (あふれる番も拒む)
pub(super) fn steps(all: u32, (top, levels): (u32, u32), (first, slices): (u32, u32)) -> Option<Vec<u32>> {
    let mut found = Vec::new();
    for slice in first..slices {
        for level in top.saturating_add(1)..levels {
            found.push(step(all, levels, (slice, level))?);
        }
    }
    Some(found)
}

/// ID3D11DeviceContext::GenerateMips。
///
/// # 契約
/// - 拒む: 文脈とシェーダの見え方でない、縮小の旗の無い資源、縮小した段を作れない形、測っていない範囲なら `End`
/// - 後: 見え方が NULL なら何も変えない。他は [`steps`] の番ごとに、前の段を縮めた段 @test(sake::guests d3d11mips::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn generate_mips(ctx: &mut Ctx<'_, '_, Dxgi>, (this, view): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::GenerateMips";
    ctx.dll().context(API, this.0)?;
    if view.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let (_, found) = ctx.dll().view(API, view.0, Role::Shader)?;
    let (id, format, volume) = (found.resource, found.format, found.dimension == Dimension::Volume);
    let resource = ctx.dll().resource_of(id)?;
    if resource.misc & MISC_MIPS == 0 {
        return Err(unsupported(API, D3d11Case::MipFlag));
    }
    if support(format) & AUTOGEN == 0 || fields(format).is_none() {
        return Err(unsupported(API, D3d11Case::MipFormat));
    }
    let steps = steps(resource.mips, found.range.mips, found.range.slices).ok_or(unsupported(API, D3d11Case::MipRange))?;
    for to in steps {
        shrink(ctx, id, format, to, volume)?;
    }
    Ok(Reply::Return(0))
}

/// 段 `level` の画素の並び。
pub(super) const fn grid(level: Level) -> Grid {
    Grid { row: level.row, slice: level.slice, size: level.size }
}

/// 資源 `id` の番 `to` を、一つ前の番を縮めて作る。
///
/// # 契約
/// - 拒む: 番が無いか、中身の外なら内部の不変条件の違反
/// - 後: 番 `to` が縮めた中身 @test(sake::guests d3d11mips::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番はどの値でも (無い番は拒む)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, u32, u32, bool) -> Result<(), End>)]
fn shrink(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, format: u32, to: u32, volume: bool) -> Result<(), End> {
    let outside = || state("縮める段の番");
    let resource = ctx.dll().resource_of(id)?;
    let from = to.checked_sub(1).ok_or_else(outside)?;
    let (from, to) = resource.part(from).zip(resource.part(to)).ok_or_else(outside)?;
    let [_, _, deep] = from.level.size;
    let len = from.level.slice.checked_mul(deep).ok_or_else(outside)?;
    let texels = store::read(ctx, id, from.offset, len)?;
    let made = halved(format, &texels, (grid(from.level), grid(to.level)), volume).ok_or_else(outside)?;
    store::write(ctx, id, to.offset, &made)
}
