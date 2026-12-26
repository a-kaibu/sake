//! 問い合わせ (ID3D11Query・ID3D11Predicate) と、文脈の Begin・End・GetData。
//!
//! 命令はすぐに終わるので、End の後の答えはいつも出来ている。

use super::command::{Command, submit};
use sake::guest::Va;
use sake::win::args::{Bool32, ComObject, DataLength, Flags};
use super::Kind as Child;
use sake_d3d11_core::pipeline::Slot;
use super::bind::{attach, hand};
use super::create::{failed, words};
use sake_d3d11_core::describe::Refused;
use sake_d3d11_core::query::{Data, Progress, Query, Ask, Asked, creatable, creatable10, known_counter10, predicable10, size, size10};
use sake::end::End;
use sake::win::state;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::object::{Kind, face, make, make_shown, put, put_words};
use sake_d3d11_core::faces::Face;
use sake_d3d11_core::lives::Id;
use crate::dxgi::{Dxgi, E_INVALIDARG, INVALID_CALL, S_FALSE, UNSUPPORTED};
use sake::win::kernel32::clock::PERFORMANCE_FREQUENCY;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, [u32; _], (u32, Face)) -> Result<Reply, End>)]
fn asked(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, device: Id, [kind, misc]: [u32; 2], (out, shown): (u32, Face)) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let made = make_shown(ctx, Kind::Child(Child::Query(Query::new(Asked { kind, misc }))), vec![device], Vec::new(), shown)?;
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
    asked(ctx, API, device, [kind, misc], (out.get(), Face::Main))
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
    let desc = words::<3>(ctx, API, desc.get())?.filter(|[kind, misc, context]| creatable(Asked { kind: *kind, misc: *misc }, *context));
    let Some([kind, misc, context]) = desc.filter(|_| out.get() != 0) else {
        return failed(ctx, API, out.get(), Refused::Bad);
    };
    let query = Query::new(Asked { kind, misc }).on(context);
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
    Ok(Reply::Return(size(query.kind).ok_or(state("問い合わせの種類"))?))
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

/// 問い合わせ `id` の進み方を、直ちの文脈 `context` で変える。
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Id, Progress) -> Result<(), End>)]
pub(super) fn advance(ctx: &mut Ctx<'_, '_, Dxgi>, context: Id, id: Id, progress: Progress) -> Result<(), End> {
    let Kind::Child(Child::Query(found)) = &ctx.dll().object(id)?.kind else {
        return Err(state("問い合わせでないオブジェクト"));
    };
    if found.counts() {
        let counting = &mut ctx.dll_mut().pipeline_mut(context)?.counting;
        if progress == Progress::Open { counting.insert(id) } else { counting.remove(&id) };
    }
    if let Kind::Child(Child::Query(query)) = &mut ctx.dll_mut().object_mut(id)?.kind {
        query.advance(progress);
    }
    Ok(())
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
pub(super) fn begin(ctx: &mut Ctx<'_, '_, Dxgi>, (this, query): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::Begin";
    let context = ctx.dll().context(API, this.0)?;
    let (id, _) = ctx.dll().query(API, query.0)?;
    submit(ctx, API, context, Command::Begin(id))?;
    Ok(Reply::Return(0))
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
pub(super) fn end(ctx: &mut Ctx<'_, '_, Dxgi>, (this, query): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::End";
    let context = ctx.dll().context(API, this.0)?;
    let (id, _) = ctx.dll().query(API, query.0)?;
    submit(ctx, API, context, Command::End(id))?;
    Ok(Reply::Return(0))
}

/// 問い合わせ `query` の答えを `out` へ書く。
///
/// # 契約
/// - 拒む: 問い合わせでないか、書けない出力先なら `End`
/// - 後: 大きさがあって出力先が NULL か、合わない旗か大きさは E_INVALIDARG、End の前は DXGI_ERROR_INVALID_CALL、他は大きさが 0 でなければ答えを書いて S_OK @test(sake::guests d3d10objects::the_default_host_matches_windows) @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, (Va, u32, u32), bool) -> Result<Reply, End>)]
fn answered(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, query: u32, (out, len, flags): (Va, u32, u32), legacy: bool) -> Result<Reply, End> {
    let (_, query) = ctx.dll().query(api, query)?;
    if out.get() == 0 && len != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let bytes = match query.data(Ask { flags, len }, PERFORMANCE_FREQUENCY, legacy) {
        Data::Bad => return Ok(Reply::Return(E_INVALIDARG)),
        Data::Unready => return Ok(Reply::Return(INVALID_CALL)),
        Data::Ready(bytes) => bytes,
    };
    if len != 0 {
        put(ctx, api, out.get(), &bytes)?;
    }
    Ok(Reply::Return(S_OK))
}

/// ID3D11DeviceContext::GetData。
///
/// # 契約
/// - 拒む: 文脈と問い合わせでないか、書けない出力先なら `End`
/// - 後: [`answered`] の D3D11 の大きさの答え @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(super) fn get_data(ctx: &mut Ctx<'_, '_, Dxgi>, (this, query, out, len, flags): (ComObject, ComObject, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::GetData";
    let context = ctx.dll().context(API, this.0)?;
    if ctx.dll().deferred(context)? {
        return Ok(Reply::Return(INVALID_CALL));
    }
    answered(ctx, API, query.0, (out, len.0, flags.0), false)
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
    asked(ctx, API, device, [kind, misc], (out.get(), Face::Main))
}

/// ID3D10Device1::CreateQuery。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: [`creatable10`] の受ける説明なら D3D10 の面で S_OK、出力先が NULL なら S_FALSE、他は E_INVALIDARG で NULL @test(sake::guests d3d10objects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_query10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Device1::CreateQuery";
    let device = ctx.dll().device(API, this.0)?.0;
    let Some([kind, misc]) = words::<2>(ctx, API, desc.get())?.filter(|[kind, misc]| creatable10(Asked { kind: *kind, misc: *misc })) else {
        return failed(ctx, API, out.get(), Refused::Bad);
    };
    asked(ctx, API, device, [kind, misc], (out.get(), Face::D3d10Query))
}

/// ID3D10Device1::CreatePredicate。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: [`predicable10`] の受ける説明なら D3D10 の面で S_OK、出力先が NULL なら S_FALSE、他は E_INVALIDARG で NULL @test(sake::guests d3d10objects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_predicate10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Device1::CreatePredicate";
    let device = ctx.dll().device(API, this.0)?.0;
    let Some([kind, misc]) = words::<2>(ctx, API, desc.get())?.filter(|[kind, misc]| predicable10(Asked { kind: *kind, misc: *misc })) else {
        return failed(ctx, API, out.get(), Refused::Bad);
    };
    asked(ctx, API, device, [kind, misc], (out.get(), Face::D3d10Query))
}

/// ID3D10Device1::CreateCounter — ソフトウェアの描画器は装置ごとの数え上げを持たない。
///
/// # 契約
/// - 拒む: 装置でないか、読めない番地なら `End`
/// - 後: どれも出力先に触らず、D3D10_COUNTER の番号は DXGI_ERROR_UNSUPPORTED、他と説明が NULL なら E_INVALIDARG @test(sake::guests d3d10objects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_counter10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, _out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Device1::CreateCounter";
    ctx.dll().device(API, this.0)?;
    let known = words::<2>(ctx, API, desc.get())?.is_some_and(|[counter, _]| known_counter10(counter));
    Ok(Reply::Return(if known { UNSUPPORTED } else { E_INVALIDARG }))
}

/// 問い合わせの面 `this` の装置の直ちの文脈。
fn immediate(ctx: &Ctx<'_, '_, Dxgi>, api: &'static str, this: u32) -> Result<Id, End> {
    let id = ctx.dll().id(api, this)?;
    ctx.dll().kept(ctx.dll().device_of(id)?)
}

/// ID3D10Asynchronous::Begin。
///
/// # 契約
/// - 拒む: 問い合わせでなければ `End`
/// - 後: 装置の直ちの文脈の Begin と同じ @test(sake::guests d3d10objects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn begin10(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID3D10Asynchronous::Begin";
    let context = immediate(ctx, API, this.0)?;
    let (id, _) = ctx.dll().query(API, this.0)?;
    submit(ctx, API, context, Command::Begin(id))?;
    Ok(Reply::Return(0))
}

/// ID3D10Asynchronous::End。
///
/// # 契約
/// - 拒む: 問い合わせでなければ `End`
/// - 後: 装置の直ちの文脈の End と同じ @test(sake::guests d3d10objects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn end10(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID3D10Asynchronous::End";
    let context = immediate(ctx, API, this.0)?;
    let (id, _) = ctx.dll().query(API, this.0)?;
    submit(ctx, API, context, Command::End(id))?;
    Ok(Reply::Return(0))
}

/// ID3D10Asynchronous::GetData。
///
/// # 契約
/// - 拒む: [`answered`] の拒むもの
/// - 後: D3D10 の大きさの答え @test(sake::guests d3d10objects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(super) fn get_data10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out, len, flags): (ComObject, Va, DataLength, Flags)) -> Result<Reply, End> {
    answered(ctx, "ID3D10Asynchronous::GetData", this.0, (out, len.0, flags.0), true)
}

/// ID3D10Asynchronous::GetDataSize。
///
/// # 契約
/// - 拒む: 問い合わせでなければ `End`
/// - 後: D3D10 の答えの大きさ @test(sake::guests d3d10objects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_data_size10(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (_, query) = ctx.dll().query("ID3D10Asynchronous::GetDataSize", this.0)?;
    Ok(Reply::Return(size10(query.kind).ok_or(state("問い合わせの種類"))?))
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
