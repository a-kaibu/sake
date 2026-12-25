//! 問い合わせ (ID3D11Query・ID3D11Predicate) と、文脈の Begin・End・GetData。
//!
//! 命令はすぐに終わるので、End の後の答えはいつも出来ている。

use sake::guest::Va;
use sake::win::args::{Bool32, ComObject, DataLength, Flags};
use super::Kind as Child;
use sake_d3d11_core::pipeline::Slot;
use super::bind::{attach, hand};
use super::create::{failed, words};
use sake_d3d11_core::describe::Refused;
use sake_d3d11_core::query::{Data, Progress, Query, creatable, size};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::object::{Kind, face, make, put, put_words};
use sake_d3d11_core::faces::Face;
use sake_d3d11_core::lives::Id;
use crate::dxgi::{Dxgi, E_INVALIDARG, INVALID_CALL, S_FALSE};
use sake::win::kernel32::clock::{PERFORMANCE_FREQUENCY, performance_count};
use sake::win::ole32::com::S_OK;

impl Dxgi {
    /// 面 `this` の問い合わせの番号と状態。
    fn query(&self, api: &'static str, this: u32) -> Result<(Id, &Query), End> {
        let id = self.id(api, this)?;
        let Kind::Child(Child::Query(query)) = &self.object(id)?.kind else {
            return Err(unsupported(api, D3d11Case::NotQuery));
        };
        Ok((id, query))
    }
}

/// 種類 `kind` と旗 `misc` の問い合わせを作り、`out` へ書く。
///
/// # 契約
/// - 拒む: 装置を持てないか、書けない番地なら `End`
/// - 後: 参照 1 の問い合わせで S_OK。出力先が NULL なら作らず S_FALSE @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (種類と旗は呼ぶ側が確かめる)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, [u32; _], u32) -> Result<Reply, End>)]
fn asked(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, device: Id, [kind, misc]: [u32; 2], out: u32) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let made = make(ctx, Kind::Child(Child::Query(Query::new(kind, misc))), vec![device], Vec::new())?;
    put(ctx, api, out, &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11Device::CreateQuery。
///
/// # 契約
/// - 拒む: 装置でない、測っていない旗、読み書きできない番地なら `End`
/// - 後: 受ける種類なら参照 1 の問い合わせで S_OK、他は E_INVALIDARG で NULL。出力先が NULL なら作らず S_FALSE @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_query(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateQuery";
    let device = ctx.dll().device(API, this.0)?.0;
    let Some([kind, misc]) = words::<2>(ctx, API, desc.get())?.filter(|[kind, _]| size(*kind).is_some()) else {
        return failed(ctx, API, out.get(), Refused::Bad);
    };
    if misc != 0 {
        return Err(unsupported(API, D3d11Case::QueryFlags));
    }
    asked(ctx, API, device, [kind, misc], out.get())
}

/// ID3D11Device3::CreateQuery1。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 作れる説明なら参照 1 の問い合わせ (条件にも使える種類は ID3D11Query1 の面) で S_OK、他は E_INVALIDARG で NULL。出力先が NULL なら E_INVALIDARG @test(sake::guests d3d11later::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_query1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device3::CreateQuery1";
    let device = ctx.dll().device(API, this.0)?.0;
    let desc = words::<3>(ctx, API, desc.get())?.filter(|[kind, misc, context]| creatable(*kind, *misc, *context));
    let Some([kind, misc, context]) = desc.filter(|_| out.get() != 0) else {
        return failed(ctx, API, out.get(), Refused::Bad);
    };
    let query = Query::new(kind, misc).on(context);
    let face_kind = if query.predicate() { Face::Query1 } else { Face::Main };
    let made = make(ctx, Kind::Child(Child::Query(query)), vec![device], Vec::new())?;
    let id = ctx.dll().id(API, made)?;
    let address = face(ctx, id, face_kind)?;
    put(ctx, API, out.get(), &address.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11Query1::GetDesc1。
///
/// # 契約
/// - 拒む: 問い合わせでないか、書けない出力先なら `End`
/// - 後: 種類・旗・文脈の種類を書く @test(sake::guests d3d11later::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn query_desc1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Query1::GetDesc1";
    let (_, query) = ctx.dll().query(API, this.0)?;
    put_words(ctx, API, out, [query.kind, query.misc, query.context])?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11Asynchronous::GetDataSize。
///
/// # 契約
/// - 拒む: 問い合わせでなければ `End`
/// - 後: 種類の答えのバイト数 @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_data_size(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (_, query) = ctx.dll().query("ID3D11Asynchronous::GetDataSize", this.0)?;
    Ok(Reply::Return(size(query.kind).unwrap_or(0)))
}

/// ID3D11Query::GetDesc。
///
/// # 契約
/// - 拒む: 問い合わせでないか、書けない出力先なら `End`
/// - 後: 種類と旗を書く @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn query_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Query::GetDesc";
    let (_, query) = ctx.dll().query(API, this.0)?;
    put_words(ctx, API, out, [query.kind, query.misc])?;
    Ok(Reply::Return(S_OK))
}

/// 問い合わせの進み方を変える。
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (ComObject, ComObject), Progress) -> Result<Reply, End>)]
fn advance(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (this, query): (ComObject, ComObject), progress: Progress) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    let (id, found) = ctx.dll().query(api, query.0)?;
    if found.counts() {
        let counting = &mut ctx.dll_mut().pipeline_mut(context)?.counting;
        if progress == Progress::Open { counting.insert(id) } else { counting.remove(&id) };
    }
    if let Kind::Child(Child::Query(query)) = &mut ctx.dll_mut().object_mut(id)?.kind {
        query.advance(progress);
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::Begin。
///
/// # 契約
/// - 拒む: 文脈と問い合わせでなければ `End`
/// - 後: End まで答えが無くなる @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 問い合わせを引く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject)) -> Result<Reply, End> {
    advance(ctx, "ID3D11DeviceContext::Begin", args, Progress::Open)
}

/// ID3D11DeviceContext::End。
///
/// # 契約
/// - 拒む: 文脈と問い合わせでなければ `End`
/// - 後: 答えが出来る。時刻の答えは今の時計 @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 問い合わせを引く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn end(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject)) -> Result<Reply, End> {
    let now = performance_count(ctx.now());
    advance(ctx, "ID3D11DeviceContext::End", args, Progress::Ended(now))
}

/// ID3D11DeviceContext::GetData。
///
/// # 契約
/// - 拒む: 文脈と問い合わせでないか、書けない出力先なら `End`
/// - 後: End の前は DXGI_ERROR_INVALID_CALL、知らない旗と大きさの違う出力先は E_INVALIDARG、他は (NULL でなければ答えを書いて) S_OK @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(super) fn get_data(ctx: &mut Ctx<'_, '_, Dxgi>, (this, query, out, len, flags): (ComObject, ComObject, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::GetData";
    ctx.dll().context(API, this.0)?;
    let (_, query) = ctx.dll().query(API, query.0)?;
    let bytes = match query.data(flags.0, len.0, PERFORMANCE_FREQUENCY) {
        Data::Bad => return Ok(Reply::Return(E_INVALIDARG)),
        Data::Unready => return Ok(Reply::Return(INVALID_CALL)),
        Data::Ready(bytes) => bytes,
    };
    if out.get() == 0 {
        return Ok(Reply::Return(S_OK));
    }
    if len.0 == 0 {
        return Err(unsupported(API, D3d11Case::QueryData));
    }
    put(ctx, API, out.get(), &bytes)?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11Device::CreatePredicate。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 隠れの条件 (旗は 0 か D3D11_QUERY_MISC_PREDICATEHINT) と流しのあふれの条件 (旗は 0) なら参照 1 の条件で S_OK、出力先が NULL なら作らず S_FALSE。旗が違えば NULL を書いて、種類が違えば書かずに E_INVALIDARG @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_predicate(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreatePredicate";
    let device = ctx.dll().device(API, this.0)?.0;
    let Some([kind, misc]) = words::<2>(ctx, API, desc.get())? else {
        return Err(unsupported(API, D3d11Case::BadPointer));
    };
    let most = match kind {
        5 => 1,
        7 => 0,
        _ => return Ok(Reply::Return(E_INVALIDARG)),
    };
    if misc > most {
        return failed(ctx, API, out.get(), Refused::Bad);
    }
    asked(ctx, API, device, [kind, misc], out.get())
}

/// ID3D11DeviceContext::SetPredication。
///
/// # 契約
/// - 拒む: 文脈と条件でなければ `End`
/// - 後: 条件 (NULL なら空) と、描かない時の値が渡した語 @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Bool32)) -> Result<Reply, End>)]
pub(super) fn set_predication(ctx: &mut Ctx<'_, '_, Dxgi>, (this, predicate, value): (ComObject, ComObject, Bool32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::SetPredication";
    let context = ctx.dll().context(API, this.0)?;
    let new = if predicate.0 == 0 {
        None
    } else {
        let (id, query) = ctx.dll().query(API, predicate.0)?;
        if !query.predicate() {
            return Err(unsupported(API, D3d11Case::NotQuery));
        }
        Some(id)
    };
    ctx.dll_mut().pipeline_mut(context)?.expected = value.0;
    attach(ctx, context, Slot::Condition, new)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::GetPredication。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: NULL でない出力先に、条件 (参照を一つ増やす) か NULL と、描かない時の値を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_predication(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out, value): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::GetPredication";
    let context = ctx.dll().context(API, this.0)?;
    hand(ctx, API, context, Slot::Condition, out.get())?;
    if value.get() != 0 {
        let known = ctx.dll().pipeline(context)?.expected;
        put(ctx, API, value.get(), &known.to_le_bytes())?;
    }
    Ok(Reply::Return(0))
}
