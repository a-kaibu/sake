//! msdmo の DMO_MEDIA_TYPE の作り方・写し方・放し方 (`Mo*MediaType`)。
//!
//! 全て Windows 実機 (guest/mediatype.golden・guest/x64mediatype.golden) で測った。型は 32 ビットで 72 バイト、x64 で 88 バイトで、後ろの三つが持ち主 `pUnk`・書式の大きさ・書式のブロック。
//! - 初期化は後ろの三語だけを書き、他の語には触れない。取れなければ E_OUTOFMEMORY と ERROR_NOT_ENOUGH_MEMORY で、`pUnk` と書式の番地を
//!   NULL にし、書式の大きさは変えない。
//! - 写しは初期化と同じに書式のブロックを取り、持ち主より前と書式の中身を写す。書式の大きさか番地が 0 なら書式は無し。`pUnk` は写さず NULL にし、
//!   AddRef も Release も呼ばない。取れなければ持ち主より前も変えない。
//! - 放すと、書式のブロックを返して `pUnk` と書式の番地を NULL にし、書式の大きさは残す。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::DataLength;
use sake::win::portable::{MediaTypeAt, WordOut};
use sake::win::word::Word;
use crate::msdmo::cases::MsdmoCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::msdmo::Msdmo;

#[cfg(kani)]
mod proofs;

/// メディアの型の関数。
pub static APIS: [Api; 6] = [
    api!(Msdmo, "MoCopyMediaType", portable mo_copy_media_type),
    api!(Msdmo, "MoCreateMediaType", portable mo_create_media_type),
    api!(Msdmo, "MoDeleteMediaType", portable mo_delete_media_type),
    api!(Msdmo, "MoDuplicateMediaType", portable mo_duplicate_media_type),
    api!(Msdmo, "MoFreeMediaType", portable mo_free_media_type),
    api!(Msdmo, "MoInitMediaType", portable mo_init_media_type),
];

/// S_OK。
const S_OK: u32 = 0;
/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;

/// 一つの型: 番地と、プログラムの番地の幅。
#[derive(Clone, Copy)]
struct Type {
    /// 型の先頭の番地。
    at: u32,
    /// 持ち主と書式の番地の欄の幅。
    width: Word,
}

/// 型の後ろの欄の番地と長さ。二つの GUID、三つの語、書式の GUID の後に、持ち主・書式の大きさ・書式の番地が番地の幅の境に並ぶ。
#[derive(Clone, Copy)]
struct Fields {
    /// 持ち主 `pUnk` の番地。
    owner: u32,
    /// 持ち主より前の欄のバイト数。x64 は番地の幅の境まで詰め物を含む。
    head: u32,
    /// 書式の大きさの欄の番地。
    format_size: u32,
    /// 書式の番地の欄の番地。
    format: u32,
    /// 型のバイト数。
    bytes: u32,
}

impl Type {
    /// 引数の型。
    const fn of(arg: MediaTypeAt) -> Type {
        Type { at: arg.at().get(), width: arg.width() }
    }

    /// 欄の番地と長さ。
    const fn fields(self) -> Fields {
        let at = self.at;
        match self.width {
            Word::Narrow => Fields { owner: at.wrapping_add(60), head: 60, format_size: at.wrapping_add(64), format: at.wrapping_add(68), bytes: 72 },
            Word::Wide => Fields { owner: at.wrapping_add(64), head: 64, format_size: at.wrapping_add(72), format: at.wrapping_add(80), bytes: 88 },
        }
    }

    /// 番地の欄に書くバイト。
    fn pointer(self, value: u32) -> Vec<u8> {
        let mut bytes = value.to_le_bytes().to_vec();
        bytes.resize(host_len(self.width.size()), 0);
        bytes
    }
}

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
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, u32, &[u8]) -> Result<(), Stop>)]
fn put(ctx: &mut Ctx<'_, '_, Msdmo>, at: u32, bytes: &[u8]) -> Result<(), Stop> {
    ctx.write_or_raise(Va::new(at), bytes)?.map_err(Stop::Reply)
}

/// 番地 `at` の語。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 読んだ語 @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, u32) -> Result<u32, Stop>)]
fn word_at(ctx: &mut Ctx<'_, '_, Msdmo>, at: u32) -> Result<u32, Stop> {
    ctx.read_or_raise::<u32>(Va::new(at))?.map_err(Stop::Reply)
}

/// 型 `of` の書式の大きさと番地。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 読んだ大きさと番地の下の 32 ビット @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, Type) -> Result<[u32; 2], Stop>)]
fn format_of(ctx: &mut Ctx<'_, '_, Msdmo>, of: Type) -> Result<[u32; 2], Stop> {
    Ok([word_at(ctx, of.fields().format_size)?, word_at(ctx, of.fields().format)?])
}

/// NULL の引数を断る。
///
/// # 契約
/// - 拒む: `null` なら E_POINTER の答え
/// - 後: 他は何もしない @test(sake::guests mediatype::the_default_host_matches_windows)
const fn refuse_null(null: bool) -> Result<(), Stop> {
    if null { Err(Stop::Reply(Reply::Return(E_POINTER))) } else { Ok(()) }
}

/// `size` バイトのブロック。
///
/// # 契約
/// - 拒む: 取れなければ最後のエラーを ERROR_NOT_ENOUGH_MEMORY にして E_OUTOFMEMORY の答え、kome の失敗なら `End`
/// - 後: ブロックの番地 @test(sake::guests mediatype::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, u32) -> Result<u32, Stop>)]
fn block(ctx: &mut Ctx<'_, '_, Msdmo>, size: u32) -> Result<u32, Stop> {
    if let Some(block) = ctx.heap_alloc(size)? {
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
/// - 失敗: 変えうる ctx — 欄を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, Type, u32) -> Result<u32, Stop>)]
fn initialize(ctx: &mut Ctx<'_, '_, Msdmo>, made: Type, size: u32) -> Result<u32, Stop> {
    put(ctx, made.fields().owner, &made.pointer(0))?;
    put(ctx, made.fields().format, &made.pointer(0))?;
    let format = if size == 0 { 0 } else { block(ctx, size)? };
    put(ctx, made.fields().format_size, &size.to_le_bytes())?;
    put(ctx, made.fields().format, &made.pointer(format))?;
    Ok(format)
}

/// 写す書式のバイト数。
///
/// # 契約
/// - 後: 大きさか番地が 0 なら 0、他は大きさ @kani(dmo_copied_format)
const fn copied([size, format]: [u32; 2]) -> u32 {
    if format == 0 { 0 } else { size }
}

/// 型 `from` を `to` へ写す。
///
/// # 契約
/// - 拒む: [`initialize`] の拒むもの、読めなければ access violation の答え
/// - 後: 持ち主より前と書式の中身が同じで、`pUnk` が NULL の型 @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書式を取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, Type, u32) -> Result<(), Stop>)]
fn copy(ctx: &mut Ctx<'_, '_, Msdmo>, to: Type, from: u32) -> Result<(), Stop> {
    let source = Type { at: from, width: to.width };
    let format = format_of(ctx, source)?;
    let size = copied(format);
    let made = initialize(ctx, to, size)?;
    let head = ctx.read_vec_or_raise(Va::new(from), host_len(to.fields().head))?.map_err(Stop::Reply)?;
    put(ctx, to.at, &head)?;
    if size != 0 {
        let [_, source] = format;
        let bytes = ctx.read_vec_or_raise(Va::new(source), host_len(size))?.map_err(Stop::Reply)?;
        put(ctx, made, &bytes)?;
    }
    Ok(())
}

/// 型 `at` の書式を放す。
///
/// # 契約
/// - 拒む: 割り当てたブロックでない書式は `api` の `Unsupported`、触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 書式のブロックを返し、`pUnk` と書式の番地を NULL にする。書式の大きさは変えない @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書式を返した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, &str, Type) -> Result<(), Stop>)]
fn release(ctx: &mut Ctx<'_, '_, Msdmo>, api: &'static str, held: Type) -> Result<(), Stop> {
    let [_, format] = format_of(ctx, held)?;
    if format != 0 {
        give_back(ctx, api, format)?;
    }
    put(ctx, held.fields().owner, &held.pointer(0))?;
    put(ctx, held.fields().format, &held.pointer(0))
}

/// ブロック `start` を返す。
///
/// # 契約
/// - 拒む: 割り当てたブロックでなければ `api` の `Unsupported`
/// - 後: ブロックは空き @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ヒープが断り、ブロックは前のまま
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, &str, u32) -> Result<(), End>)]
fn give_back(ctx: &mut Ctx<'_, '_, Msdmo>, api: &'static str, start: u32) -> Result<(), End> {
    if ctx.heap_free(start) { Ok(()) } else { Err(unsupported(api, MsdmoCase::FormatNotAllocated)) }
}

/// 新しい型を取り、`fill` で中身を作って、番地を `out` へ書く。`from` が 0 なら `size` バイトの書式の型、他は `from` の写し。
///
/// # 契約
/// - 拒む: 取れなければ `out` へ NULL を書いて [`block`] の答え、触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 新しい型の番地を `out` へ書いた @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 型を取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, &str, WordOut, u32, u32) -> Result<(), Stop>)]
fn make(ctx: &mut Ctx<'_, '_, Msdmo>, api: &'static str, out: WordOut, from: u32, size: u32) -> Result<(), Stop> {
    let slot = out.at().get();
    put(ctx, slot, &out.encoded(0))?;
    let shape = Type { at: 0, width: out.width() };
    let made = block(ctx, shape.fields().bytes)?;
    let new = Type { at: made, ..shape };
    let filled = if from == 0 { initialize(ctx, new, size).map(|_| ()) } else { copy(ctx, new, from) };
    if let Err(stop) = filled {
        if matches!(stop, Stop::Reply(Reply::Return(_))) {
            give_back(ctx, api, made)?;
        }
        return Err(stop);
    }
    put(ctx, slot, &out.encoded(made))
}

/// `MoInitMediaType(型, 書式の大きさ)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL の型は E_POINTER。他は [`initialize`] @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 型を途中まで書いて止まる
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, (MediaTypeAt, DataLength)) -> Result<Reply, End>)]
fn mo_init_media_type(ctx: &mut Ctx<'_, '_, Msdmo>, (at, size): (MediaTypeAt, DataLength)) -> Result<Reply, End> {
    finished(refuse_null(at.at().get() == 0).and_then(|()| initialize(ctx, Type::of(at), size.0).map(|_| ())))
}

/// `MoFreeMediaType(型)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL の型は E_POINTER。他は [`release`] @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 型を途中まで書いて止まる
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, (MediaTypeAt,)) -> Result<Reply, End>)]
fn mo_free_media_type(ctx: &mut Ctx<'_, '_, Msdmo>, (at,): (MediaTypeAt,)) -> Result<Reply, End> {
    finished(refuse_null(at.at().get() == 0).and_then(|()| release(ctx, "MoFreeMediaType", Type::of(at))))
}

/// `MoCopyMediaType(写す先, 写す元)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL の型は E_POINTER。他は [`copy`] @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 型を途中まで書いて止まる
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, (MediaTypeAt, MediaTypeAt)) -> Result<Reply, End>)]
fn mo_copy_media_type(ctx: &mut Ctx<'_, '_, Msdmo>, (to, from): (MediaTypeAt, MediaTypeAt)) -> Result<Reply, End> {
    finished(refuse_null(to.at().get() == 0 || from.at().get() == 0).and_then(|()| copy(ctx, Type::of(to), from.at().get())))
}

/// `MoCreateMediaType(型の番地の出力先, 書式の大きさ)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL の出力先は E_POINTER。他は [`make`] @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 型を途中まで書いて止まる
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, (WordOut, DataLength)) -> Result<Reply, End>)]
fn mo_create_media_type(ctx: &mut Ctx<'_, '_, Msdmo>, (out, size): (WordOut, DataLength)) -> Result<Reply, End> {
    finished(refuse_null(out.at().get() == 0).and_then(|()| make(ctx, "MoCreateMediaType", out, 0, size.0)))
}

/// `MoDeleteMediaType(型)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL の型は E_POINTER。他は書式を放して型も返す @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 型を途中まで書いて止まる
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, (MediaTypeAt,)) -> Result<Reply, End>)]
fn mo_delete_media_type(ctx: &mut Ctx<'_, '_, Msdmo>, (at,): (MediaTypeAt,)) -> Result<Reply, End> {
    const API: &str = "MoDeleteMediaType";
    finished(refuse_null(at.at().get() == 0).and_then(|()| {
        release(ctx, API, Type::of(at))?;
        Ok(give_back(ctx, API, at.at().get())?)
    }))
}

/// `MoDuplicateMediaType(型の番地の出力先, 写す元)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL の引数は E_POINTER で出力先を変えない。他は [`make`] @test(sake::guests mediatype::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 型を途中まで書いて止まる
#[flux_rs::spec(fn(&mut Ctx<Msdmo>, (WordOut, MediaTypeAt)) -> Result<Reply, End>)]
fn mo_duplicate_media_type(ctx: &mut Ctx<'_, '_, Msdmo>, (out, from): (WordOut, MediaTypeAt)) -> Result<Reply, End> {
    finished(refuse_null(out.at().get() == 0 || from.at().get() == 0).and_then(|()| make(ctx, "MoDuplicateMediaType", out, from.at().get(), 0)))
}
