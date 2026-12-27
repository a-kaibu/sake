//! 開いた番の画素を、文脈を通さずに書いて読む方法 (ID3D11Device3::WriteToSubresource・ReadFromSubresource)。
//!
//! どちらも番地を渡さない Map で開いた DEFAULT のテクスチャの番にだけ働く。開いた写し方が書き (読み) を含まなければ何も変えない
//! (guest/d3d11subres.golden)。

use sake_d3d11_core::copy::{Count, Strides};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength, Index};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_d3d11_core::copy::{Region, inside, rows, starts};
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::map::Access;
use sake_d3d11_core::resource::Part;

use super::copy::{extract, gather, read_box, scatter};
use crate::d3d11::cases::D3d11Case;
use crate::dxgi::Dxgi;
use crate::dxgi::object::put;

/// 開いた番 `sub` の箱 `corners`。開いた写し方が `wanted` を満たさないか、箱が空なら `None`。
///
/// # 契約
/// - 拒む: 装置と資源でないか、開いていない番か、番の外の箱なら `End`
/// - 後: 番の番号・段と範囲 @test(sake::guests d3d11subres::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 箱を読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番号や番地はどの値でも (確かめて使う)
fn opened(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (this, resource, sub, corners): (ComObject, ComObject, Index, Va), wanted: fn(Access) -> bool) -> Result<Option<(Id, Part, Region)>, End> {
    ctx.dll().device(api, this.0)?;
    let (id, found) = ctx.dll().resource(api, resource.0)?;
    let (Some(part), Some(&kind)) = (found.part(sub.0), found.opened.get(&sub.0)) else {
        return Err(unsupported(api, D3d11Case::SubresourceClosed));
    };
    let block = found.unit.block;
    let Some(region) = read_box(ctx, api, corners.get(), part.level.size)? else {
        return Ok(None);
    };
    if !inside(region, part.level.size, block) {
        return Err(unsupported(api, D3d11Case::OutsideResource));
    }
    let access = Access::of(kind).ok_or(state("開いた番の写し方"))?;
    Ok(wanted(access).then_some((id, part, region)))
}

/// ID3D11Device3::WriteToSubresource。
///
/// # 契約
/// - 拒む: [`opened`] が拒むか、読めない番地なら `End`
/// - 後: 書きで開いた番の箱の画素を、行の歩幅 `row`・面の歩幅 `slice` のゲストのメモリから写す。空の箱と読みだけの番は何も変えない @test(sake::guests d3d11subres::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index, Va, Va, DataLength, DataLength)) -> Result<Reply, End>)]
pub(super) fn write_to_subresource(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource, sub, corners, data, row, slice): (ComObject, ComObject, Index, Va, Va, DataLength, DataLength)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device3::WriteToSubresource";
    let Some((id, part, region)) = opened(ctx, API, (this, resource, sub, corners), Access::writes)? else {
        return Ok(Reply::Return(0));
    };
    let unit = ctx.dll().resource_of(id)?.unit;
    let bytes = gather(ctx, API, unit, region.1, (data.get(), row.0, slice.0))?;
    scatter(ctx, id, part, region, &bytes)?;
    Ok(Reply::Return(0))
}

/// ID3D11Device3::ReadFromSubresource。
///
/// # 契約
/// - 拒む: [`opened`] が拒むか、書けない番地なら `End`
/// - 後: 読みで開いた番の箱の画素を、行の歩幅 `row`・面の歩幅 `slice` のゲストのメモリへ写す。空の箱と書きだけの番は何も書かない @test(sake::guests d3d11subres::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, DataLength, ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn read_from_subresource(ctx: &mut Ctx<'_, '_, Dxgi>, (this, data, row, slice, resource, sub, corners): (ComObject, Va, DataLength, DataLength, ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device3::ReadFromSubresource";
    let Some((id, part, region)) = opened(ctx, API, (this, resource, sub, corners), Access::reads)? else {
        return Ok(Reply::Return(0));
    };
    let unit = ctx.dll().resource_of(id)?.unit;
    let (len, high, deep) = rows(unit, region.1).ok_or(state("読む範囲の行"))?;
    let len = usize::try_from(len).map_err(|_| state("読む行の長さ"))?;
    let places = starts(data.get(), Strides { row: row.0, slice: slice.0 }, Count { high, deep }).ok_or(unsupported(API, D3d11Case::BadPointer))?;
    let bytes = extract(ctx, id, part, region)?;
    for (place, line) in places.into_iter().zip(bytes.chunks(len.max(1))) {
        put(ctx, API, place, line)?;
    }
    Ok(Reply::Return(0))
}
