//! 問い合わせ (ID3D11Query・ID3D11Predicate) と、文脈の Begin・End・GetData。
//!
//! 命令はすぐに終わるので、End の後の答えはいつも出来ている。

use super::Kind as Child;
use super::bind::{Slot, attach, hand};
use super::create::{BAD, failed, words};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d11Case;
use crate::win::ctx::Ctx;
use crate::win::dxgi::object::{Id, Kind, make, put};
use crate::win::dxgi::{Dxgi, E_INVALIDARG, INVALID_CALL, S_FALSE};
use crate::win::kernel32::clock::{PERFORMANCE_FREQUENCY, performance_count};
use crate::win::ole32::com::S_OK;

/// 問い合わせ。
#[derive(Debug)]
pub(in crate::win) struct Query {
    /// 種類 (D3D11_QUERY)。
    kind: u32,
    /// その他の旗 (D3D11_QUERY_MISC_FLAG)。
    misc: u32,
    /// 進み方。
    progress: Progress,
}

/// 問い合わせの進み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Progress {
    /// End の前か、Begin と End の間。
    Open,
    /// End の後 (End の時の 100 ns の時計)。
    Ended(u64),
}

/// 種類 `kind` の答えのバイト数。
///
/// # 契約
/// - 拒む: 無い種類は `None`
/// - 後: D3D11_QUERY の 16 種の大きさ @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_query_sizes)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
pub(super) const fn size(kind: u32) -> Option<u32> {
    match kind {
        0 | 5 | 7 | 9 | 11 | 13 | 15 => Some(4),
        1 | 2 => Some(8),
        3 | 6 | 8 | 10 | 12 | 14 => Some(16),
        4 => Some(88),
        _ => None,
    }
}

impl Query {
    /// 条件にも使える問い合わせ (ID3D11Predicate) か。
    ///
    /// # 契約
    /// - 後: 隠れの条件と、流しのあふれの条件なら真 @test(sake::guests d3d11make::the_default_host_matches_windows)
    pub(in crate::win) const fn predicate(&self) -> bool {
        matches!(self.kind, 5 | 7 | 9 | 11 | 13 | 15)
    }

    /// End の後の答え。描いた物が無いので、数はどれも 0。
    ///
    /// # 契約
    /// - 拒む: 種類が無ければ `None`
    /// - 後: 出来事は 1、時刻は End の時の QueryPerformanceCounter の値、途切れは QueryPerformanceFrequency の値と 0 (後ろの詰め物は書かない)、他は 0 @test(sake::guests d3d11use::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 時計はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self, u64) -> Option<Vec<u8>>)]
    fn answer(&self, ended: u64) -> Option<Vec<u8>> {
        Some(match self.kind {
            0 => 1u32.to_le_bytes().to_vec(),
            2 => ended.to_le_bytes().to_vec(),
            3 => PERFORMANCE_FREQUENCY.to_le_bytes().into_iter().chain([0; 4]).collect(),
            kind => vec![0; usize::try_from(size(kind)?).ok()?],
        })
    }
}

impl Dxgi {
    /// 面 `this` の問い合わせの番号と状態。
    ///
    /// # 契約
    /// - 拒む: 問い合わせの面でなければ `End`
    /// - 後: 問い合わせ
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<(Id, &Query), End>)]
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
    let made = make(ctx, Kind::Child(Child::Query(Query { kind, misc, progress: Progress::Open })), vec![device], Vec::new())?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_query(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateQuery";
    let device = ctx.dll().device(API, this)?.0;
    let Some([kind, misc]) = words::<2>(ctx, API, desc)?.filter(|[kind, _]| size(*kind).is_some()) else {
        return failed(ctx, API, out, BAD);
    };
    if misc != 0 {
        return Err(unsupported(API, D3d11Case::QueryFlags));
    }
    asked(ctx, API, device, [kind, misc], out)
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_data_size(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (u32,)) -> Result<Reply, End> {
    let (_, query) = ctx.dll().query("ID3D11Asynchronous::GetDataSize", this)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn query_desc(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Query::GetDesc";
    let (_, query) = ctx.dll().query(API, this)?;
    let bytes: Vec<u8> = [query.kind, query.misc].into_iter().flat_map(u32::to_le_bytes).collect();
    put(ctx, API, out, &bytes)?;
    Ok(Reply::Return(S_OK))
}

/// 問い合わせの進み方を変える。
///
/// # 契約
/// - 拒む: 文脈と問い合わせでなければ `End`
/// - 後: 問い合わせが `progress` になる。描いた物を数える問い合わせは、終わるまで文脈が覚える
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文脈が覚えた後で、問い合わせが無くて止まる (内部の不変条件の違反)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (u32, u32), Progress) -> Result<Reply, End>)]
fn advance(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (this, query): (u32, u32), progress: Progress) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this)?;
    let (id, found) = ctx.dll().query(api, query)?;
    if !matches!(found.kind, 0 | 2 | 3) {
        let counting = &mut ctx.dll_mut().pipeline_mut(context)?.counting;
        if progress == Progress::Open { counting.insert(id) } else { counting.remove(&id) };
    }
    if let Kind::Child(Child::Query(query)) = &mut ctx.dll_mut().object_mut(id)?.kind {
        query.progress = progress;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, Dxgi>, args: (u32, u32)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn end(ctx: &mut Ctx<'_, '_, Dxgi>, args: (u32, u32)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_data(ctx: &mut Ctx<'_, '_, Dxgi>, (this, query, out, len, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::GetData";
    ctx.dll().context(API, this)?;
    let (_, query) = ctx.dll().query(API, query)?;
    if flags > 1 || (len != 0 && size(query.kind) != Some(len)) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Progress::Ended(ended) = query.progress else {
        return Ok(Reply::Return(INVALID_CALL));
    };
    if out == 0 {
        return Ok(Reply::Return(S_OK));
    }
    if len == 0 {
        return Err(unsupported(API, D3d11Case::QueryData));
    }
    let bytes = query.answer(ended).unwrap_or_default();
    put(ctx, API, out, &bytes)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_predicate(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreatePredicate";
    let device = ctx.dll().device(API, this)?.0;
    let Some([kind, misc]) = words::<2>(ctx, API, desc)? else {
        return Err(unsupported(API, D3d11Case::BadPointer));
    };
    let most = match kind {
        5 => 1,
        7 => 0,
        _ => return Ok(Reply::Return(E_INVALIDARG)),
    };
    if misc > most {
        return failed(ctx, API, out, BAD);
    }
    asked(ctx, API, device, [kind, misc], out)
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_predication(ctx: &mut Ctx<'_, '_, Dxgi>, (this, predicate, value): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::SetPredication";
    let context = ctx.dll().context(API, this)?;
    let new = if predicate == 0 {
        None
    } else {
        let (id, query) = ctx.dll().query(API, predicate)?;
        if !query.predicate() {
            return Err(unsupported(API, D3d11Case::NotQuery));
        }
        Some(id)
    };
    ctx.dll_mut().pipeline_mut(context)?.expected = value;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_predication(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out, value): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::GetPredication";
    let context = ctx.dll().context(API, this)?;
    hand(ctx, API, context, Slot::Condition, out)?;
    if value != 0 {
        let known = ctx.dll().pipeline(context)?.expected;
        put(ctx, API, value, &known.to_le_bytes())?;
    }
    Ok(Reply::Return(0))
}
