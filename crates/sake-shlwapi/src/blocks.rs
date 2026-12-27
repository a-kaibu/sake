//! 文字列の写し (`SHStrDupA`・`SHStrDupW`) と、プロセスの間で渡すブロック (序数 7 から 10 の `SHAllocShared`・`SHLockShared`・
//! `SHUnlockShared`・`SHFreeShared`)。
//!
//! Windows 実機 (guest/shlmisc.golden・shlmisc.ja-golden) で測った決まり:
//! - SHStrDup は CoTaskMemAlloc のブロックに終わりの 0 までの写しを作って S_OK。NULL の文字列は出力先に NULL を書いて
//!   E_INVALIDARG。A は既定の ANSI コードページから変換する (変換できない列は MultiByteToWideChar の置き換えの文字)。
//! - 自分のプロセスの SHAllocShared のブロックは 8 バイトの境の、頼まれた大きさの写し (元が NULL なら 0)。何度 SHLockShared しても
//!   同じ番地。SHUnlockShared と SHFreeShared は 1。
//! - プロセス 0 の SHAllocShared はハンドルを返して最後のエラーを 0 にし、SHLockShared は NULL、SHFreeShared は 1 で何もしない。
//!   NULL のハンドルの SHLockShared は NULL、SHFreeShared は 1。
//! - 他は最後のエラーを変えない。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, TRUE, api, unsupported};
use sake::win::args::{DataLength, ProcessNumber, SharedBlock};
use crate::cases::ShlwapiCase;
use sake::win::ctx::Ctx;
use sake::win::env::abi::{self, Guest};
use sake::win::error::WinError;
use sake::win::kernel32::codepage::cp932::{self, Invalid};
use sake_kernel32::codepage::{Length, read_bytes, read_units};
use sake::win::kernel32::codepage::western_unit;
use sake::run::CodePage;

use super::Shlwapi;

/// 写しとブロックの関数。
pub static APIS: [Api; 6] = [
    api!(Shlwapi, "SHAllocShared", sh_alloc_shared),
    api!(Shlwapi, "SHFreeShared", sh_free_shared),
    api!(Shlwapi, "SHLockShared", sh_lock_shared),
    api!(Shlwapi, "SHStrDupA", sh_str_dup_a),
    api!(Shlwapi, "SHStrDupW", sh_str_dup_w),
    api!(Shlwapi, "SHUnlockShared", sh_unlock_shared),
];

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// ブロックの頭の大きさ (ハンドルは頭の番地、渡す番地はその後ろ)。
const HEAD: u32 = 8;

/// ブロックの持ち主のプロセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Owner {
    /// 自分のプロセス。
    #[save(1)]
    Here,
    /// プロセス 0 (無いプロセス)。
    #[save(2)]
    Nowhere,
}

/// 番号 `process` のプロセスが、自分のプロセス `own` から見て誰か。
///
/// # 契約
/// - 拒む: 自分と 0 の他のプロセスは `None` (測っていない)
/// - 後: 0 は `Nowhere`、自分は `Here` @kani(shared_owners)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
const fn owner_of(process: u32, own: u32) -> Option<Owner> {
    if process == 0 {
        Some(Owner::Nowhere)
    } else if process == own {
        Some(Owner::Here)
    } else {
        None
    }
}

/// 持ち主が `kept` (知らないハンドルは `None`) のハンドル `shared` への、プロセス `asked` からの SHLockShared の答えの番地。
///
/// # 契約
/// - 拒む: 知らないハンドルと、プロセス 0 のブロックの自分からの問い (測っていない) は `None`
/// - 後: NULL のハンドルとプロセス 0 からの問いは 0、自分のブロックは頭の後ろ @kani(shared_locks) @test(sake::guests shlmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
const fn locked(shared: u32, kept: Option<Owner>, asked: Owner) -> Option<u32> {
    if shared == 0 {
        return Some(0);
    }
    match (kept, asked) {
        (Some(Owner::Here | Owner::Nowhere), Owner::Nowhere) => Some(0),
        (Some(Owner::Here), Owner::Here) => Some(shared.wrapping_add(HEAD)),
        (Some(Owner::Nowhere), Owner::Here) | (None, Owner::Here | Owner::Nowhere) => None,
    }
}

/// 持ち主が `kept` のハンドル `shared` の、プロセス `asked` からの SHFreeShared がブロックを返すか。
///
/// # 契約
/// - 拒む: 知らないハンドルと、プロセス 0 のブロックの自分からの解放 (測っていない) は `None`
/// - 後: NULL のハンドルとプロセス 0 からの解放は偽 (何もしない)、自分のブロックは真 @kani(shared_locks) @test(sake::guests shlmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
const fn freed(shared: u32, kept: Option<Owner>, asked: Owner) -> Option<bool> {
    match locked(shared, kept, asked) {
        None => None,
        Some(place) => Some(place != 0),
    }
}

/// `units` 単位の文字列の写しの大きさ (終わりの 0 を含むバイトの数)。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない大きさは `None`
/// - 後: 単位の数に 1 を足した 2 倍 @kani(duplicate_sizes)
///
/// 篩型で絞らない: 数はどの値でも (あふれれば拒む)
fn duplicate_size(units: usize) -> Option<u32> {
    u32::try_from(units).ok()?.checked_add(1)?.checked_mul(2)
}

/// 単位の列 `units` (終わりの 0 を含まない) の写しを作り、番地を `out` に書く。
///
/// # 契約
/// - 拒む: 確保できない大きさは `Unsupported`、kome の失敗は `End`。書けない出力先はアクセス違反の答え
/// - 後: CoTaskMemAlloc のブロックに終わりの 0 までの写しがあり、番地を `out` に書いて S_OK @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
///
/// 篩型で絞らない: 列はどの長さでも (大きさを確かめて写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, &[u16], Va) -> Result<Reply, End>)]
fn duplicate(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, units: &[u16], out: Va) -> Result<Reply, End> {
    let size = duplicate_size(units.len()).ok_or(unsupported(api, ShlwapiCase::OutOfHeap))?;
    let block = ctx.heap_alloc(size)?.ok_or(unsupported(api, ShlwapiCase::OutOfHeap))?;
    let bytes: Vec<u8> = units.iter().chain(core::iter::once(&0)).flat_map(|unit| unit.to_le_bytes()).collect();
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), &bytes).or_unsupported(api, ShlwapiCase::OutOfHeap)?;
    written(ctx, out, block, S_OK)
}

/// 番地 `block` を出力先 `out` に書き、`answer` を返す。
///
/// # 契約
/// - 拒む: kome の失敗は `End`。書けない出力先はアクセス違反の答え
/// - 後: `out` に `block` を書いて `answer` @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, Va, u32, u32) -> Result<Reply, End>)]
fn written(ctx: &mut Ctx<'_, '_, Shlwapi>, out: Va, block: u32, answer: u32) -> Result<Reply, End> {
    Ok(match ctx.write_or_raise(out, &block.to_le_bytes())? {
        Ok(()) => Reply::Return(answer),
        Err(raise) => raise,
    })
}

/// 既定の ANSI コードページのバイトの列を、変換できない列を置き換えて UTF-16 にする (旗の無い MultiByteToWideChar)。
///
/// # 契約
/// - 拒む: なし (置き換える変換は全ての列に文字を返す)。変換が失敗したと答えれば `None`
/// - 後: 932 は置き換える表の文字、1252 は表の文字 @test(sake::guests shlmisc_matches_japanese_windows) @test(sake::guests shlmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列はどの長さでも (写すだけ)
pub(super) fn converted(bytes: &[u8], code_page: CodePage) -> Option<Vec<u16>> {
    match code_page {
        CodePage::Western => Some(bytes.iter().map(|&byte| western_unit(byte)).collect()),
        CodePage::Japanese => cp932::decode(bytes, Invalid::Replace).ok(),
    }
}

/// SHStrDupA (CoTaskMemAlloc の、UTF-16 の写し)。
///
/// # 契約
/// - 拒む: 読めない文字列と確保できない大きさは `Unsupported`、kome の失敗は `End`。書けない出力先はアクセス違反の答え
/// - 後: NULL の文字列は出力先に NULL を書いて E_INVALIDARG。他は [`converted`] の [`duplicate`]。最後のエラーは変えない @test(sake::guests shlmisc::the_default_host_matches_windows) @test(sake::guests shlmisc_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`duplicate`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
fn sh_str_dup_a(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, out): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "SHStrDupA";
    if text.get() == 0 {
        return written(ctx, out, 0, E_INVALIDARG);
    }
    let mut bytes = read_bytes(ctx.process(), ctx.env(), text.get(), Length::Terminated)?.ok_or(unsupported(API, ShlwapiCase::UnreadableText))?;
    bytes.pop();
    let units = converted(&bytes, ctx.core().code_page).ok_or(unsupported(API, ShlwapiCase::UnreadableText))?;
    duplicate(ctx, API, &units, out)
}

/// SHStrDupW (CoTaskMemAlloc の写し)。
///
/// # 契約
/// - 拒む: 読めない文字列と確保できない大きさは `Unsupported`、kome の失敗は `End`。書けない出力先はアクセス違反の答え
/// - 後: NULL の文字列は出力先に NULL を書いて E_INVALIDARG。他は [`duplicate`]。最後のエラーは変えない @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`duplicate`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, Va)) -> Result<Reply, End>)]
fn sh_str_dup_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (text, out): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "SHStrDupW";
    if text.get() == 0 {
        return written(ctx, out, 0, E_INVALIDARG);
    }
    let mut units = read_units(ctx.process(), ctx.env(), text.get(), Length::Terminated)?.ok_or(unsupported(API, ShlwapiCase::UnreadableText))?;
    units.pop();
    duplicate(ctx, API, &units, out)
}

/// SHAllocShared (プロセスに渡すブロックを作る)。
///
/// # 契約
/// - 拒む: 自分と 0 の他のプロセス、読めない元、確保できない大きさは `Unsupported`、kome の失敗は `End`
/// - 後: 元の写し (元が NULL なら 0) のブロックのハンドル。プロセス 0 なら最後のエラーは 0、他は変えない @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, DataLength, ProcessNumber)) -> Result<Reply, End>)]
fn sh_alloc_shared(ctx: &mut Ctx<'_, '_, Shlwapi>, (data, size, process): (Va, DataLength, ProcessNumber)) -> Result<Reply, End> {
    const API: &str = "SHAllocShared";
    let owner = owner_of(process.0, ctx.core().pid).ok_or(unsupported(API, ShlwapiCase::SharedWithOtherProcess))?;
    let whole = size.0.checked_add(HEAD).ok_or(unsupported(API, ShlwapiCase::OutOfHeap))?;
    let contents = if data.get() == 0 {
        Vec::new()
    } else {
        abi::read_vec(ctx.process(), ctx.env(), data, sake::guest::host_len(size.0)).or_unsupported(API, ShlwapiCase::UnreadableText)?
    };
    let shared = ctx.heap_alloc_zeroed(whole)?.ok_or(unsupported(API, ShlwapiCase::OutOfHeap))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(shared.wrapping_add(HEAD)), &contents).or_unsupported(API, ShlwapiCase::OutOfHeap)?;
    ctx.dll_mut().shared.insert(shared, owner);
    match owner {
        Owner::Here => Ok(Reply::Return(shared)),
        Owner::Nowhere => ctx.fail(WinError::SUCCESS, shared),
    }
}

/// 引数のプロセスの持ち主と、ブロック `shared` を作ったときの持ち主 (知らないハンドルなら `None`)。
///
/// # 契約
/// - 拒む: 自分と 0 の他のプロセスは `api` の `Unsupported`
/// - 後: [`owner_of`] の持ち主と、覚えている持ち主 @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (引くだけ)
fn owners(ctx: &Ctx<'_, '_, Shlwapi>, api: &'static str, shared: SharedBlock, process: ProcessNumber) -> Result<(Owner, Option<Owner>), End> {
    let asked = owner_of(process.0, ctx.core().pid).ok_or(unsupported(api, ShlwapiCase::SharedWithOtherProcess))?;
    Ok((asked, ctx.dll().shared.get(&shared.0).copied()))
}

/// SHLockShared (ブロックの番地)。
///
/// # 契約
/// - 拒む: 自分と 0 の他のプロセスと、[`locked`] の拒むハンドルは `Unsupported`
/// - 後: [`locked`] の番地。最後のエラーは変えない @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (SharedBlock, ProcessNumber)) -> Result<Reply, End>)]
fn sh_lock_shared(ctx: &mut Ctx<'_, '_, Shlwapi>, (shared, process): (SharedBlock, ProcessNumber)) -> Result<Reply, End> {
    const API: &str = "SHLockShared";
    let (asked, kept) = owners(ctx, API, shared, process)?;
    let place = locked(shared.0, kept, asked).ok_or(unsupported(API, ShlwapiCase::UnknownShared))?;
    Ok(Reply::Return(place))
}

/// SHUnlockShared (番地を手放す)。
///
/// # 契約
/// - 拒む: SHLockShared の答えでない番地 (NULL は Windows 自身が落ちる) は `Unsupported`
/// - 後: 1。何も変えない @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn sh_unlock_shared(ctx: &mut Ctx<'_, '_, Shlwapi>, (place,): (Va,)) -> Result<Reply, End> {
    let shared = place.get().wrapping_sub(HEAD);
    let kept = ctx.dll().shared.get(&shared).copied();
    if place.get() == 0 || locked(shared, kept, Owner::Here) != Some(place.get()) {
        return Err(unsupported("SHUnlockShared", ShlwapiCase::UnknownShared));
    }
    Ok(Reply::Return(TRUE))
}

/// SHFreeShared (ブロックを返す)。
///
/// # 契約
/// - 拒む: 自分と 0 の他のプロセスと、[`freed`] の拒むハンドルは `Unsupported`
/// - 後: 1。[`freed`] が真ならブロックは無い。最後のエラーは変えない @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (SharedBlock, ProcessNumber)) -> Result<Reply, End>)]
fn sh_free_shared(ctx: &mut Ctx<'_, '_, Shlwapi>, (shared, process): (SharedBlock, ProcessNumber)) -> Result<Reply, End> {
    const API: &str = "SHFreeShared";
    let (asked, kept) = owners(ctx, API, shared, process)?;
    let gone = freed(shared.0, kept, asked).ok_or(unsupported(API, ShlwapiCase::UnknownShared))?;
    if gone {
        ctx.dll_mut().shared.remove(&shared.0);
        ctx.heap_return(shared.0, "共有のブロック")?;
    }
    Ok(Reply::Return(TRUE))
}
