//! 資源の中身を写す方法 (UpdateSubresource・CopySubresourceRegion・CopyResource と、旗の付いた UpdateSubresource1・CopySubresourceRegion1) と、捨てる方法 (Discard*)。
//!
//! 実機 (guest/d3d11use.golden): 空か逆さの箱、無い番、仲間でない形、寸法の違う資源への呼び出しは何も変えない。
//! 写し先か写し元の外へ出る箱は装置を外すので、ここでは止める。同じ資源の重なる範囲は、写す前の中身を写す。

use sake_d3d11_core::copy::{Count, Strides};
use sake::win::args::{ComObject, DataLength, Flags, Index, Number};
use super::resource::Resource;
use sake_d3d11_core::copy::{Region, alike, constants, copies, inside, lines, region, rows, starts, twins, updates};
use sake_d3d11_core::resource::{Part, Usage};
use super::store;
use sake_d3d11_core::unit::Unit;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use sake_d3d11_core::lives::Id;
use super::command::{Command, submit};
use sake::win::state;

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
    for place in starts(memory, Strides { row, slice }, Count { high, deep }).ok_or_else(bad)? {
        let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(place), len).or_unsupported(api, D3d11Case::BadPointer)?;
        all.extend_from_slice(&bytes);
    }
    Ok(all)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (中身の外は拒む)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Part, Region, &[u8]) -> Result<(), End>)]
pub(super) fn scatter(ctx: &mut Ctx<'_, '_, Dxgi>, id: Id, part: Part, region: Region, bytes: &[u8]) -> Result<(), End> {
    let (starts, len) = lines(ctx.dll().resource_of(id)?.unit, part, region).ok_or(state("資源の範囲の位置"))?;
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
pub(super) fn read_box(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, corners: u32, whole: [u32; 3]) -> Result<Option<Region>, End> {
    Ok(match super::create::words(ctx, api, corners)? {
        None => Some(([0; 3], whole)),
        Some(corners) => region(corners),
    })
}

/// 資源の番 `sub` の箱 `corners` の画素を、行の歩幅 `row`・面の歩幅 `slice` のゲストのメモリ `data` から、旗 `flags` で書き換える。
///
/// # 契約
/// - 拒む: 文脈と資源でない、DEFAULT でない資源、資源の外へ出る箱、読めない番地なら `End`
/// - 後: 箱の画素をゲストのメモリから写す。空か逆さの箱、無い番、受けない旗、[`constants`] に当たらない定数のバッファの箱は何も変えない @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11copies::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (ComObject, ComObject, Index, Va), (Va, DataLength, DataLength), u32) -> Result<Reply, End>)]
fn update(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (this, resource, sub, corners): (ComObject, ComObject, Index, Va), (data, row, slice): (Va, DataLength, DataLength), flags: u32) -> Result<Reply, End> {
    if ctx.dll().drops(api, this.0)? {
        return Ok(Reply::Return(0));
    }
    let context = ctx.dll().context(api, this.0)?;
    let (id, found) = ctx.dll().resource(api, resource.0)?;
    if found.usage != Usage::Default || found.samples != 1 {
        return Err(unsupported(api, D3d11Case::UpdateTarget));
    }
    let boxed = found.bind & sake_d3d11_core::resource::BIND_CONSTANT != 0 && corners.get() != 0;
    let unit = found.unit;
    let Some(part) = found.part(sub.0).filter(|_| updates(flags)) else {
        return Ok(Reply::Return(0));
    };
    let Some(region) = read_box(ctx, api, corners.get(), part.level.size)? else {
        return Ok(Reply::Return(0));
    };
    if !inside(region, part.level.size, unit.block) {
        return Err(unsupported(api, D3d11Case::OutsideResource));
    }
    if boxed && !constants(region, flags) {
        return Ok(Reply::Return(0));
    }
    let bytes = gather(ctx, api, unit, region.1, (data.get(), row.0, slice.0))?;
    submit(ctx, api, context, Command::Write { to: id, sub: sub.0, region: region.into(), bytes })?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::UpdateSubresource。
///
/// # 契約
/// - 拒む: [`update`] が拒めば `End`
/// - 後: 旗の無い [`update`] @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index, Va, Va, DataLength, DataLength)) -> Result<Reply, End>)]
pub(super) fn update_subresource(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource, sub, corners, data, row, slice): (ComObject, ComObject, Index, Va, Va, DataLength, DataLength)) -> Result<Reply, End> {
    update(ctx, "ID3D11DeviceContext::UpdateSubresource", (this, resource, sub, corners), (data, row, slice), 0)
}

/// ID3D11DeviceContext1::UpdateSubresource1。
///
/// # 契約
/// - 拒む: [`update`] が拒めば `End`
/// - 後: 旗の付いた [`update`] @test(sake::guests d3d11copies::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index, Va, Va, DataLength, DataLength, Flags)) -> Result<Reply, End>)]
pub(super) fn update_subresource1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource, sub, corners, data, row, slice, flags): (ComObject, ComObject, Index, Va, Va, DataLength, DataLength, Flags)) -> Result<Reply, End> {
    update(ctx, "ID3D11DeviceContext1::UpdateSubresource1", (this, resource, sub, corners), (data, row, slice), flags.0)
}

/// 文脈 `this` の写す命令の、写し先と写し元。
fn ends<'a>(dxgi: &'a Dxgi, api: &'static str, (this, to, from): (u32, u32, u32)) -> Result<[(Id, &'a Resource); 2], End> {
    dxgi.context(api, this)?;
    let (target, source) = (dxgi.resource(api, to)?, dxgi.resource(api, from)?);
    if target.1.usage == Usage::Immutable { Err(unsupported(api, D3d11Case::CopyTarget)) } else { Ok([target, source]) }
}

/// 写し先と写し元の資源の番と、写し先の角と、写し元の箱。
type Copied = (ComObject, Index, [Number; 3], ComObject, Index, Va);

/// 写し元の箱の画素を、旗 `flags` で写し先へ写す。
///
/// # 契約
/// - 拒む: 文脈と資源でない、IMMUTABLE の写し先、標本が二つ以上の資源、写し元か写し先の外へ出る箱、読めない番地なら `End`
/// - 後: 写し元の箱の画素を写し先へ写す。空か逆さの箱、無い番、仲間でない形、受けない旗は何も変えない @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11copies::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, ComObject, Copied, u32) -> Result<Reply, End>)]
fn copy(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, this: ComObject, (to, to_sub, corner, from, from_sub, corners): Copied, flags: u32) -> Result<Reply, End> {
    if ctx.dll().drops(api, this.0)? {
        return Ok(Reply::Return(0));
    }
    let context = ctx.dll().context(api, this.0)?;
    let [(to, target), (from, source)] = ends(ctx.dll(), api, (this.0, to.0, from.0))?;
    if target.samples != 1 || source.samples != 1 {
        return Err(unsupported(api, D3d11Case::CopyTarget));
    }
    let block = target.unit.block;
    let parts = target.part(to_sub.0).zip(source.part(from_sub.0)).filter(|_| alike(target, source) && copies(flags));
    let Some((into, part)) = parts else {
        return Ok(Reply::Return(0));
    };
    let Some(region) = read_box(ctx, api, corners.get(), part.level.size)? else {
        return Ok(Reply::Return(0));
    };
    let place = (corner.map(|at| at.0), region.1);
    if !inside(region, part.level.size, block) || !inside(place, into.level.size, block) {
        return Err(unsupported(api, D3d11Case::OutsideResource));
    }
    submit(ctx, api, context, Command::Copy { to, to_sub: to_sub.0, place: place.into(), from, from_sub: from_sub.0, region: region.into() })?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::CopySubresourceRegion。
///
/// # 契約
/// - 拒む: [`copy`] が拒めば `End`
/// - 後: 旗の無い [`copy`] @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index, Number, Number, Number, ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn copy_subresource_region(ctx: &mut Ctx<'_, '_, Dxgi>, (this, to, to_sub, x, y, z, from, from_sub, corners): (ComObject, ComObject, Index, Number, Number, Number, ComObject, Index, Va)) -> Result<Reply, End> {
    copy(ctx, "ID3D11DeviceContext::CopySubresourceRegion", this, (to, to_sub, [x, y, z], from, from_sub, corners), 0)
}

/// ID3D11DeviceContext1::CopySubresourceRegion1。
///
/// # 契約
/// - 拒む: [`copy`] が拒めば `End`
/// - 後: 旗の付いた [`copy`] @test(sake::guests d3d11copies::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index, Number, Number, Number, ComObject, Index, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn copy_subresource_region1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, to, to_sub, x, y, z, from, from_sub, corners, flags): (ComObject, ComObject, Index, Number, Number, Number, ComObject, Index, Va, Flags)) -> Result<Reply, End> {
    copy(ctx, "ID3D11DeviceContext1::CopySubresourceRegion1", this, (to, to_sub, [x, y, z], from, from_sub, corners), flags.0)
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn copy_resource(ctx: &mut Ctx<'_, '_, Dxgi>, (this, to, from): (ComObject, ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::CopyResource";
    if ctx.dll().drops(API, this.0)? {
        return Ok(Reply::Return(0));
    }
    let context = ctx.dll().context(API, this.0)?;
    let [(to, target), (from, source)] = ends(ctx.dll(), API, (this.0, to.0, from.0))?;
    if !twins(target, source) || to == from {
        return Ok(Reply::Return(0));
    }
    for sub in 0..target.subs() {
        let part = ctx.dll().resource_of(from)?.part(sub).ok_or(state("資源の番が無い"))?;
        let whole = ([0; 3], part.level.size);
        submit(ctx, API, context, Command::Copy { to, to_sub: sub, place: whole.into(), from, from_sub: sub, region: whole.into() })?;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext1::DiscardResource — 中身を使わないという知らせ。
///
/// # 契約
/// - 拒む: 文脈と資源でなければ `End`
/// - 後: 中身は残る @test(sake::guests d3d11copies::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn discard_resource(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext1::DiscardResource";
    ctx.dll().context(API, this.0)?;
    ctx.dll().resource(API, resource.0)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext1::DiscardView — 見える中身を使わないという知らせ。
///
/// # 契約
/// - 拒む: 文脈と見え方でなければ `End`
/// - 後: 中身は残る @test(sake::guests d3d11copies::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn discard_view(ctx: &mut Ctx<'_, '_, Dxgi>, (this, view): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext1::DiscardView";
    ctx.dll().context(API, this.0)?;
    ctx.dll().any_view(API, view.0)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext1::DiscardView1 — 見える中身の四角を使わないという知らせ。
///
/// # 契約
/// - 拒む: 文脈と見え方でなければ `End`
/// - 後: 中身は残る @test(sake::guests d3d11copies::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, Number)) -> Result<Reply, End>)]
pub(super) fn discard_view1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, view, _rects, _count): (ComObject, ComObject, Va, Number)) -> Result<Reply, End> {
    discard_view(ctx, (this, view))
}
