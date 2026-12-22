//! msdmo の DMO_MEDIA_TYPE の作り方・写し方・放し方 (`Mo*MediaType`)。
//!
//! 全て Windows 実機 (guest/mediatype.golden) で測った。型は 18 語で、後ろの三つが持ち主 `pUnk`・書式の大きさ・書式のブロック。
//! - 初期化は後ろの三語だけを書き、他の語には触れない。取れなければ E_OUTOFMEMORY と ERROR_NOT_ENOUGH_MEMORY で、`pUnk` と書式の番地を
//!   NULL にし、書式の大きさは変えない。
//! - 写しは初期化と同じに書式のブロックを取り、前の 15 語と書式の中身を写す。書式の大きさか番地が 0 なら書式は無し。`pUnk` は写さず NULL にし、
//!   AddRef も Release も呼ばない。取れなければ前の 15 語も変えない。
//! - 放すと、書式のブロックを返して `pUnk` と書式の番地を NULL にし、書式の大きさは残す。

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::MsdmoCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::msdmo::{Msdmo, needs};

#[cfg(kani)]
mod proofs;

/// メディアの型の関数。
pub static APIS: [Api; 6] = [
    api!(Msdmo, "MoCopyMediaType", mo_copy_media_type),
    api!(Msdmo, "MoCreateMediaType", mo_create_media_type),
    api!(Msdmo, "MoDeleteMediaType", mo_delete_media_type),
    api!(Msdmo, "MoDuplicateMediaType", mo_duplicate_media_type),
    api!(Msdmo, "MoFreeMediaType", mo_free_media_type),
    api!(Msdmo, "MoInitMediaType", mo_init_media_type),
];

/// S_OK。
const S_OK: u32 = 0;
/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;

/// 型のバイト数。
const TYPE_SIZE: u32 = 72;
/// `pUnk` の位置。その後に書式の大きさと番地が続く。
const OWNER: u32 = 60;
/// 書式の大きさの位置。
const FORMAT_SIZE: u32 = 64;
/// 書式の番地の位置。
const FORMAT: u32 = 68;

/// 途中で決まった関数の答え: 止まる [`End`] か、access violation か HRESULT の答え。
enum Stop {
    End(End),
    Reply(Reply),
}

impl From<End> for Stop {
    fn from(end: End) -> Self {
        Stop::End(end)
    }
}

/// 型の処理の結果 `done` を関数の答えにする。
///
/// # 契約
/// - 拒む: 止まる結果はその `End`
/// - 後: 成功は S_OK、他は途中で決まった答え @test(sake::guests mediatype::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(Result<(), Stop>) -> Result<Reply, End>)]
fn finished(done: Result<(), Stop>) -> Result<Reply, End> {
    match done {
        Ok(()) => Ok(Reply::Return(S_OK)),
        Err(Stop::Reply(reply)) => Ok(reply),
        Err(Stop::End(end)) => Err(end),
    }
}

/// 番地 `at` へ `bytes` を書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え、kome の失敗なら `End`
/// - 後: 書いた @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, u32, &[u8]) -> Result<(), Stop>)]
fn put(ctx: &mut Ctx<'_, '_, Msdmo>, at: u32, bytes: &[u8]) -> Result<(), Stop> {
    ctx.write_or_raise(Va::new(at), bytes)?.map_err(Stop::Reply)
}

/// 番地 `at` の二つの語。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 読んだ語 @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, u32) -> Result<[u32; 2], Stop>)]
fn pair(ctx: &mut Ctx<'_, '_, Msdmo>, at: u32) -> Result<[u32; 2], Stop> {
    ctx.read_or_raise::<[u32; 2]>(Va::new(at))?.map_err(Stop::Reply)
}

/// NULL の引数を断る。
///
/// # 契約
/// - 拒む: `null` なら E_POINTER の答え
/// - 後: 他は何もしない @test(sake::guests mediatype::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(bool) -> Result<(), Stop>)]
const fn refuse_null(null: bool) -> Result<(), Stop> {
    if null { Err(Stop::Reply(Reply::Return(E_POINTER))) } else { Ok(()) }
}

/// `size` バイトのブロック。
///
/// # 契約
/// - 拒む: 取れなければ最後のエラーを ERROR_NOT_ENOUGH_MEMORY にして E_OUTOFMEMORY の答え、kome の失敗なら `End`
/// - 後: ブロックの番地 @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (ヒープが断る)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, u32) -> Result<u32, Stop>)]
fn block(ctx: &mut Ctx<'_, '_, Msdmo>, size: u32) -> Result<u32, Stop> {
    if let Some(block) = needs::heap_alloc(ctx, size)? {
        return Ok(block);
    }
    ctx.set_last_error(WinError::NOT_ENOUGH_MEMORY)?;
    Err(Stop::Reply(Reply::Return(E_OUTOFMEMORY)))
}

/// 型 `at` を、`size` バイトの書式のブロックを持つ型にする。
///
/// # 契約
/// - 拒む: 取れなければ `pUnk` と書式の番地を NULL にして [`block`] の答え、書けなければ access violation の答え、kome の失敗なら `End`
/// - 後: `pUnk` は NULL、書式の大きさは `size`、書式は新しいブロック (0 バイトなら NULL)。その番地を返す @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書いた後で止まる
///
/// 篩型で絞らない: 番地と大きさはどの値でも (ヒープとメモリが断る)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, u32, u32) -> Result<u32, Stop>)]
fn initialize(ctx: &mut Ctx<'_, '_, Msdmo>, at: u32, size: u32) -> Result<u32, Stop> {
    put(ctx, at.wrapping_add(OWNER), &[0; 4])?;
    put(ctx, at.wrapping_add(FORMAT), &[0; 4])?;
    let format = if size == 0 { 0 } else { block(ctx, size)? };
    put(ctx, at.wrapping_add(FORMAT_SIZE), &size.to_le_bytes())?;
    put(ctx, at.wrapping_add(FORMAT), &format.to_le_bytes())?;
    Ok(format)
}

/// 写す書式のバイト数。
///
/// # 契約
/// - 後: 大きさか番地が 0 なら 0、他は大きさ @kani(dmo_copied_format)
///
/// 篩型で絞らない: 語はどの値でも (ゲストの型の欄)
#[flux_rs::spec(fn([u32; 2]) -> u32)]
const fn copied([size, format]: [u32; 2]) -> u32 {
    if format == 0 { 0 } else { size }
}

/// 型 `from` を `to` へ写す。
///
/// # 契約
/// - 拒む: [`initialize`] の拒むもの、読めなければ access violation の答え
/// - 後: 前の 15 語と書式の中身が同じで、`pUnk` が NULL の型 @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書式を取った後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, u32, u32) -> Result<(), Stop>)]
fn copy(ctx: &mut Ctx<'_, '_, Msdmo>, to: u32, from: u32) -> Result<(), Stop> {
    let format = pair(ctx, from.wrapping_add(FORMAT_SIZE))?;
    let size = copied(format);
    let made = initialize(ctx, to, size)?;
    let head = ctx.read_or_raise::<[u8; 60]>(Va::new(from))?.map_err(Stop::Reply)?;
    put(ctx, to, &head)?;
    if size != 0 {
        let [_, source] = format;
        let at = ctx.at();
        let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(source), host_len(size)).or_raise(at)?.map_err(Stop::Reply)?;
        put(ctx, made, &bytes)?;
    }
    Ok(())
}

/// 型 `at` の書式を放す。
///
/// # 契約
/// - 拒む: 割り当てたブロックでない書式は `api` の `Unsupported`、触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 書式のブロックを返し、`pUnk` と書式の番地を NULL にする。書式の大きさは変えない @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書式を返した後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, &str, u32) -> Result<(), Stop>)]
fn release(ctx: &mut Ctx<'_, '_, Msdmo>, api: &'static str, at: u32) -> Result<(), Stop> {
    let [_, format] = pair(ctx, at.wrapping_add(FORMAT_SIZE))?;
    if format != 0 {
        give_back(ctx, api, format)?;
    }
    put(ctx, at.wrapping_add(OWNER), &[0; 4])?;
    put(ctx, at.wrapping_add(FORMAT), &[0; 4])
}

/// ブロック `start` を返す。
///
/// # 契約
/// - 拒む: 割り当てたブロックでなければ `api` の `Unsupported`
/// - 後: ブロックは空き @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ヒープが断り、ブロックは前のまま
///
/// 篩型で絞らない: 番地はどの値でも (ヒープが確かめる)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, &str, u32) -> Result<(), End>)]
fn give_back(ctx: &mut Ctx<'_, '_, Msdmo>, api: &'static str, start: u32) -> Result<(), End> {
    if needs::heap_free(ctx, start) { Ok(()) } else { Err(unsupported(api, MsdmoCase::FormatNotAllocated)) }
}

/// 新しい型を取り、`fill` で中身を作って、番地を `out` へ書く。`from` が 0 なら `size` バイトの書式の型、他は `from` の写し。
///
/// # 契約
/// - 拒む: 取れなければ `out` へ NULL を書いて [`block`] の答え、触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 新しい型の番地を `out` へ書いた @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 型を取った後で止まる
///
/// 篩型で絞らない: 番地と大きさはどの値でも (ヒープとメモリが断る)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, &str, u32, u32, u32) -> Result<(), Stop>)]
fn make(ctx: &mut Ctx<'_, '_, Msdmo>, api: &'static str, out: u32, from: u32, size: u32) -> Result<(), Stop> {
    put(ctx, out, &[0; 4])?;
    let made = block(ctx, TYPE_SIZE)?;
    let filled = if from == 0 { initialize(ctx, made, size).map(|_| ()) } else { copy(ctx, made, from) };
    if let Err(stop) = filled {
        if matches!(stop, Stop::Reply(Reply::Return(_))) {
            give_back(ctx, api, made)?;
        }
        return Err(stop);
    }
    put(ctx, out, &made.to_le_bytes())
}

/// `MoInitMediaType(型, 書式の大きさ)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL の型は E_POINTER。他は [`initialize`] @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 型を途中まで書いて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, (u32, u32)) -> Result<Reply, End>)]
fn mo_init_media_type(ctx: &mut Ctx<'_, '_, Msdmo>, (at, size): (u32, u32)) -> Result<Reply, End> {
    finished(refuse_null(at == 0).and_then(|()| initialize(ctx, at, size).map(|_| ())))
}

/// `MoFreeMediaType(型)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL の型は E_POINTER。他は [`release`] @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 型を途中まで書いて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, (u32,)) -> Result<Reply, End>)]
fn mo_free_media_type(ctx: &mut Ctx<'_, '_, Msdmo>, (at,): (u32,)) -> Result<Reply, End> {
    finished(refuse_null(at == 0).and_then(|()| release(ctx, "MoFreeMediaType", at)))
}

/// `MoCopyMediaType(写す先, 写す元)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL の型は E_POINTER。他は [`copy`] @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 型を途中まで書いて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, (u32, u32)) -> Result<Reply, End>)]
fn mo_copy_media_type(ctx: &mut Ctx<'_, '_, Msdmo>, (to, from): (u32, u32)) -> Result<Reply, End> {
    finished(refuse_null(to == 0 || from == 0).and_then(|()| copy(ctx, to, from)))
}

/// `MoCreateMediaType(型の番地の出力先, 書式の大きさ)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL の出力先は E_POINTER。他は [`make`] @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 型を途中まで書いて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, (u32, u32)) -> Result<Reply, End>)]
fn mo_create_media_type(ctx: &mut Ctx<'_, '_, Msdmo>, (out, size): (u32, u32)) -> Result<Reply, End> {
    finished(refuse_null(out == 0).and_then(|()| make(ctx, "MoCreateMediaType", out, 0, size)))
}

/// `MoDeleteMediaType(型)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL の型は E_POINTER。他は書式を放して型も返す @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 型を途中まで書いて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, (u32,)) -> Result<Reply, End>)]
fn mo_delete_media_type(ctx: &mut Ctx<'_, '_, Msdmo>, (at,): (u32,)) -> Result<Reply, End> {
    const API: &str = "MoDeleteMediaType";
    finished(refuse_null(at == 0).and_then(|()| {
        release(ctx, API, at)?;
        Ok(give_back(ctx, API, at)?)
    }))
}

/// `MoDuplicateMediaType(型の番地の出力先, 写す元)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL の引数は E_POINTER で出力先を変えない。他は [`make`] @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 型を途中まで書いて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, (u32, u32)) -> Result<Reply, End>)]
fn mo_duplicate_media_type(ctx: &mut Ctx<'_, '_, Msdmo>, (out, from): (u32, u32)) -> Result<Reply, End> {
    finished(refuse_null(out == 0 || from == 0).and_then(|()| make(ctx, "MoDuplicateMediaType", out, from, 0)))
}
