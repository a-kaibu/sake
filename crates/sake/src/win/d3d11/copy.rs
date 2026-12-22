//! 資源の中身を写す方法 (UpdateSubresource・CopySubresourceRegion・CopyResource)。
//!
//! 実機 (guest/d3d11use.golden): 空か逆さの箱、無い番、仲間でない形、寸法の違う資源への呼び出しは何も変えない。
//! 写し先か写し元の外へ出る箱は装置を外すので、ここでは止める。同じ資源の重なる範囲は、写す前の中身を写す。

use super::resource::{Part, Resource, Usage};
use super::store;
use super::unit::{Block, Unit, family};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d11Case;
use crate::win::ctx::Ctx;
use crate::win::dxgi::Dxgi;
use crate::win::dxgi::object::Id;
use crate::win::state;

/// 画素の範囲: 先頭と寸法。
type Region = ([u32; 3], [u32; 3]);

/// 箱 (D3D11_BOX の語) の範囲。
///
/// # 契約
/// - 拒む: 空か逆さなら `None`
/// - 後: 左上手前の角と、右下奥までの寸法 @test(sake::guests d3d11use::the_default_host_matches_windows) @kani(d3d11_boxes)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn([u32; _]) -> Option<Region>)]
pub(super) const fn region(corners: [u32; 6]) -> Option<Region> {
    let [left, top, front, right, bottom, back] = corners;
    if left < right && top < bottom && front < back {
        Some(([left, top, front], [right.wrapping_sub(left), bottom.wrapping_sub(top), back.wrapping_sub(front)]))
    } else {
        None
    }
}

/// 範囲 `region` が寸法 `size` の中にあり、単位の境に揃うか (右と下の端は、寸法の端でも良い)。
///
/// # 契約
/// - 後: どの辺も寸法を超えず、先頭が単位の倍数で、終わりが単位の倍数か寸法の端なら真 @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// 篩型で絞らない: 寸法はどの値でも (あふれは偽)
#[flux_rs::spec(fn(Region, [u32; _], Block) -> bool)]
fn inside((from, extent): Region, size: [u32; 3], block: Block) -> bool {
    let [_, _, deep] = size;
    let [wide, high] = block.edges();
    let steps = [wide, high, 1];
    let fits = from.iter().zip(extent).zip(size.iter().zip(steps)).all(|((from, extent), (size, step))| {
        // 単位より小さい段は単位の区画で数える。
        let whole = size.next_multiple_of(step);
        from.checked_add(extent).is_some_and(|end| end <= whole && (end.is_multiple_of(step) || end == *size)) && from.is_multiple_of(step)
    });
    fits && deep > 0
}

/// 範囲の一行のバイト数・行の数・面の数。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 単位で数えた行の長さと数
///
/// 篩型で絞らない: 寸法はどの値でも (あふれは拒む)
#[flux_rs::spec(fn(Unit, [u32; _]) -> Option<(u32, u32, u32)>)]
fn rows(unit: Unit, [width, height, depth]: [u32; 3]) -> Option<(u32, u32, u32)> {
    Some((unit.across(width).checked_mul(unit.bytes)?, unit.down(height), depth))
}

/// ゲストの `memory` から、行の歩幅 `row`・面の歩幅 `slice` で寸法 `size` の画素を、詰めた行の並びに読む。
///
/// # 契約
/// - 拒む: 読めない番地なら `End`
/// - 後: 面・行の順に詰めたバイト列 (歩幅 0 は同じ行を繰り返す) @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地と歩幅はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Unit, [u32; _], (u32, u32, u32)) -> Result<Vec<u8>, End>)]
pub(super) fn gather(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, unit: Unit, size: [u32; 3], (memory, row, slice): (u32, u32, u32)) -> Result<Vec<u8>, End> {
    let bad = || unsupported(api, D3d11Case::BadPointer);
    let (len, high, deep) = rows(unit, size).ok_or_else(bad)?;
    let len = usize::try_from(len).map_err(|_| bad())?;
    let mut all = Vec::new();
    for z in 0..deep {
        for y in 0..high {
            let place = z.checked_mul(slice).zip(y.checked_mul(row)).and_then(|(z, y)| memory.checked_add(z)?.checked_add(y)).ok_or_else(bad)?;
            let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(place), len).or_unsupported(api, D3d11Case::BadPointer)?;
            all.extend_from_slice(&bytes);
        }
    }
    Ok(all)
}

/// 番 `part` の中の範囲の、行ごとの位置と長さ。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ内部の不変条件の違反
/// - 後: 面・行の順の、中身の中の位置の並びと、一行のバイト数
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Unit, Part, Region) -> Result<(Vec<u32>, u32), End>)]
fn lines(unit: Unit, part: Part, (from, extent): Region) -> Result<(Vec<u32>, u32), End> {
    let outside = || state("資源の範囲の位置");
    let [x, y, z] = from;
    let (len, high, deep) = rows(unit, extent).ok_or_else(outside)?;
    let (first, top) = (unit.across(x).checked_mul(unit.bytes).ok_or_else(outside)?, unit.down(y));
    let mut starts = Vec::new();
    for plane in 0..deep {
        for line in 0..high {
            let start = z.checked_add(plane).and_then(|z| z.checked_mul(part.level.slice))
                .and_then(|z| part.offset.checked_add(z))
                .zip(top.checked_add(line).and_then(|y| y.checked_mul(part.level.row)))
                .and_then(|(z, y)| z.checked_add(y)?.checked_add(first));
            starts.push(start.ok_or_else(outside)?);
        }
    }
    Ok((starts, len))
}

/// 資源 `id` の番 `part` の範囲を、詰めた行の並びに読む。
///
/// # 契約
/// - 前: 範囲は段の中 @caller
/// - 拒む: 資源でないか、中身の外なら内部の不変条件の違反
/// - 後: 面・行の順に詰めたバイト列 @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Part, Region) -> Result<Vec<u8>, End>)]
fn extract(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, part: Part, region: Region) -> Result<Vec<u8>, End> {
    let (starts, len) = lines(ctx.dll().resource_of(id)?.unit, part, region)?;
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (中身の外は拒む)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Part, Region, &[u8]) -> Result<(), End>)]
pub(super) fn scatter(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, part: Part, region: Region, bytes: &[u8]) -> Result<(), End> {
    let (starts, len) = lines(ctx.dll().resource_of(id)?.unit, part, region)?;
    let len = usize::try_from(len).map_err(|_| state("資源の行の長さ"))?;
    for (start, row) in starts.into_iter().zip(bytes.chunks(len.max(1))) {
        store::write(ctx, id, start, row)?;
    }
    Ok(())
}

/// ゲストの D3D11_BOX (NULL なら段の全体)。
///
/// # 契約
/// - 拒む: 読めない番地なら `End`
/// - 後: 空か逆さの箱は `Ok(None)`、他は範囲 @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, [u32; _]) -> Result<Option<Region>, End>)]
fn read_box(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, corners: u32, whole: [u32; 3]) -> Result<Option<Region>, End> {
    Ok(match super::create::words(ctx, api, corners)? {
        None => Some(([0; 3], whole)),
        Some(corners) => region(corners),
    })
}

/// ID3D11DeviceContext::UpdateSubresource。
///
/// # 契約
/// - 拒む: 文脈と資源でない、DEFAULT でない資源、資源の外へ出る箱、箱を渡した定数のバッファ、読めない番地なら `End`
/// - 後: 箱の画素をゲストのメモリから写す。空か逆さの箱と無い番は何も変えない @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn update_subresource(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource, sub, corners, data, row, slice): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::UpdateSubresource";
    ctx.dll().context(API, this)?;
    let (id, found) = ctx.dll().resource(API, resource)?;
    let constant = found.bind & super::resource::BIND_CONSTANT != 0;
    if found.usage != Usage::Default || found.samples != 1 || (constant && corners != 0) {
        return Err(unsupported(API, D3d11Case::UpdateTarget));
    }
    let unit = found.unit;
    let Some(part) = found.part(sub) else {
        return Ok(Reply::Return(0));
    };
    let Some(region) = read_box(ctx, API, corners, part.level.size)? else {
        return Ok(Reply::Return(0));
    };
    if !inside(region, part.level.size, unit.block) {
        return Err(unsupported(API, D3d11Case::OutsideResource));
    }
    let bytes = gather(ctx, API, unit, region.1, (data, row, slice))?;
    scatter(ctx, id, part, region, &bytes)?;
    Ok(Reply::Return(0))
}

/// 二つの資源の画素を写せるか (同じ次元で、同じ仲間の形)。
///
/// # 契約
/// - 後: 次元と仲間が同じなら真 @test(sake::guests d3d11use::the_default_host_matches_windows)
fn alike(to: &Resource, from: &Resource) -> bool {
    to.shape == from.shape && family(to.format) == family(from.format)
}

/// 文脈 `this` の写す命令の、写し先と写し元。
///
/// # 契約
/// - 拒む: 文脈と資源でないか、IMMUTABLE の写し先なら `End`
/// - 後: 写し先と写し元の順の資源
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn<'a>(&Dxgi, &str, (u32, u32, u32)) -> Result<[(Id, &Resource); _], End>)]
fn ends<'a>(dxgi: &'a Dxgi, api: &'static str, (this, to, from): (u32, u32, u32)) -> Result<[(Id, &'a Resource); 2], End> {
    dxgi.context(api, this)?;
    let (target, source) = (dxgi.resource(api, to)?, dxgi.resource(api, from)?);
    if target.1.usage == Usage::Immutable { Err(unsupported(api, D3d11Case::CopyTarget)) } else { Ok([target, source]) }
}

/// ID3D11DeviceContext::CopySubresourceRegion。
///
/// # 契約
/// - 拒む: 文脈と資源でない、IMMUTABLE の写し先、標本が二つ以上の資源、写し元か写し先の外へ出る箱、読めない番地なら `End`
/// - 後: 写し元の箱の画素を写し先へ写す。空か逆さの箱、無い番、仲間でない形は何も変えない @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn copy_subresource_region(ctx: &mut Ctx<'_, '_, Dxgi>, (this, to, to_sub, x, y, z, from, from_sub, corners): (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::CopySubresourceRegion";
    let [(to, target), (from, source)] = ends(ctx.dll(), API, (this, to, from))?;
    if target.samples != 1 || source.samples != 1 {
        return Err(unsupported(API, D3d11Case::CopyTarget));
    }
    let block = target.unit.block;
    let parts = target.part(to_sub).zip(source.part(from_sub)).filter(|_| alike(target, source));
    let Some((into, part)) = parts else {
        return Ok(Reply::Return(0));
    };
    let Some(region) = read_box(ctx, API, corners, part.level.size)? else {
        return Ok(Reply::Return(0));
    };
    let place = ([x, y, z], region.1);
    if !inside(region, part.level.size, block) || !inside(place, into.level.size, block) {
        return Err(unsupported(API, D3d11Case::OutsideResource));
    }
    let bytes = extract(ctx, from, part, region)?;
    scatter(ctx, to, into, place, &bytes)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::CopyResource。
///
/// # 契約
/// - 拒む: 文脈と資源でないか、IMMUTABLE の写し先なら `End`
/// - 後: 次元・仲間・寸法・段・枚・標本の数が同じ、別の資源なら全ての番を写す。他は何も変えない @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn copy_resource(ctx: &mut Ctx<'_, '_, Dxgi>, (this, to, from): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::CopyResource";
    let [(to, target), (from, source)] = ends(ctx.dll(), API, (this, to, from))?;
    let sizes = |resource: &Resource| resource.levels.iter().map(|level| level.size).collect::<Vec<_>>();
    let same = alike(target, source) && target.array == source.array && target.samples == source.samples && sizes(target) == sizes(source);
    if !same || to == from {
        return Ok(Reply::Return(0));
    }
    for sub in 0..target.subs() {
        let parts = ctx.dll().resource_of(to)?.part(sub).zip(ctx.dll().resource_of(from)?.part(sub));
        let (into, part) = parts.ok_or(state("資源の番が無い"))?;
        let whole = ([0; 3], part.level.size);
        let bytes = extract(ctx, from, part, whole)?;
        scatter(ctx, to, into, whole, &bytes)?;
    }
    Ok(Reply::Return(0))
}
