//! メモリの中の SID を作り・調べ・写す関数 (advapi32 の `InitializeSid`・`IsValidSid`・`GetLengthSid`・`CopySid`・`EqualSid` など)。
//!
//! どれも呼び出し元のメモリだけを触る。Windows 実機 (guest/sids.golden) で、確かめるのは `InitializeSid` の部分の数と `IsValidSid`
//! だけで、長さ・場所・写し・等しさは、版と部分の数の壊れた SID にもそのまま答える。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::advapi32::Advapi32;
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use super::{REVISION, sid_len};

/// メモリの中の SID の関数。
pub static APIS: [Api; 9] = [
    api!(Advapi32, "CopySid", copy_sid),
    api!(Advapi32, "EqualSid", equal_sid),
    api!(Advapi32, "GetLengthSid", get_length_sid),
    api!(Advapi32, "GetSidIdentifierAuthority", get_sid_identifier_authority),
    api!(Advapi32, "GetSidLengthRequired", get_sid_length_required),
    api!(Advapi32, "GetSidSubAuthority", get_sid_sub_authority),
    api!(Advapi32, "GetSidSubAuthorityCount", get_sid_sub_authority_count),
    api!(Advapi32, "InitializeSid", initialize_sid),
    api!(Advapi32, "IsValidSid", is_valid_sid),
];

/// 部分の数の上限 (SID_MAX_SUB_AUTHORITIES)。
pub(super) const MOST_SUB_AUTHORITIES: u8 = 15;

/// 版 `revision` と部分の数 `count` の SID が正しいか。
///
/// # 契約
/// - 拒む: なし
/// - 後: 版の下の 4 ビットが 1 で、部分が 15 個までなら真 (上の 4 ビットは見ない) @kani(sid_validity) @test(sake::guests sids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 版と数はゲストの値で、u8 の全ての値をとる
#[flux_rs::spec(fn(u8, u8) -> bool)]
pub(in crate::win::advapi32) const fn valid(revision: u8, count: u8) -> bool {
    revision & 0xF == REVISION && count <= MOST_SUB_AUTHORITIES
}

/// 部分の数 `count` の SID の、部分 `index` の場所 (先頭からのバイト)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 頭の後の 4 バイトずつで、数を超える番号もそのまま数える (32 ビットで回る) @kani(sid_places) @test(sake::guests sids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(u32) -> u32)]
const fn part_at(index: u32) -> u32 {
    index.wrapping_mul(4).wrapping_add(8)
}

/// 番地 `sid` の正しい SID のバイト。確かめてから読む関数が使う。
///
/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: 全てを読めて [`valid`] ならそのバイト、そうでなければ (NULL も) `None` @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<Option<Vec<u8>>, End>)]
pub(in crate::win::advapi32) fn read_valid(ctx: &mut Ctx<'_, '_, Advapi32>, sid: Va) -> Result<Option<Vec<u8>>, End> {
    let Ok([revision, count]) = abi::read_value::<[u8; 2]>(ctx.process(), ctx.env(), sid).or_fault()? else { return Ok(None) };
    if !valid(revision, count) {
        return Ok(None);
    }
    Ok(abi::read_vec(ctx.process(), ctx.env(), sid, sid_len(count)).or_fault()?.ok())
}

/// 番地 `sid` の SID のバイト (部分の数の言う長さ)。
///
/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: 頭と部分のバイト。読めなければ access violation の返事 @test(sake::guests sids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<Result<Vec<u8>, Reply>, End>)]
fn read_sid(ctx: &mut Ctx<'_, '_, Advapi32>, sid: Va) -> Result<Result<Vec<u8>, Reply>, End> {
    let count = match part_count(ctx, sid)? {
        Ok(count) => count,
        Err(reply) => return Ok(Err(reply)),
    };
    let at = ctx.at();
    abi::read_vec(ctx.process(), ctx.env(), sid, sid_len(count)).or_raise(at)
}

/// # 契約
/// - 拒む: 触れない番地は access violation の返事
/// - 後: 部分が 15 個まで (数は BYTE の引数) なら、版 1・数・権限の 8 バイトを書いて TRUE (部分には触れず、最後のエラーは変えない)。超えれば何も書かずに ERROR_INVALID_PARAMETER で FALSE @test(sake::guests sids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頭を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, u32)) -> Result<Reply, End>)]
fn initialize_sid(ctx: &mut Ctx<'_, '_, Advapi32>, (sid, authority, count): (Va, Va, u32)) -> Result<Reply, End> {
    let [count, ..] = count.to_le_bytes();
    if count > MOST_SUB_AUTHORITIES {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let [a0, a1, a2, a3, a4, a5] = match ctx.read_or_raise::<[u8; 6]>(authority)? {
        Ok(authority) => authority,
        Err(reply) => return Ok(reply),
    };
    if let Err(reply) = place_sid(ctx, sid, &[REVISION, count, a0, a1, a2, a3, a4, a5])? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: なし
/// - 後: 部分の数 (BYTE の引数) の SID の大きさ [`sid_len`]。上限を見ず、最後のエラーは変えない @test(sake::guests sids::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32,)) -> Result<Reply, End>)]
fn get_sid_length_required(_ctx: &mut Ctx<'_, '_, Advapi32>, (count,): (u32,)) -> Result<Reply, End> {
    let [count, ..] = count.to_le_bytes();
    Ok(Reply::Return(bytes_needed(count)))
}

/// 番地 `sid` の SID の部分の数。
///
/// # 契約
/// - 拒む: 触れない番地は、部分の数の番地 (`sid` の次) の access violation の返事。kome の失敗は `End`
/// - 後: 2 バイト目の値 @test(sake::guests rawptr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 数はゲストの値で、どの値もとる
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<Result<u8, Reply>, End>)]
pub(in crate::win::advapi32) fn part_count(ctx: &mut Ctx<'_, '_, Advapi32>, sid: Va) -> Result<Result<u8, Reply>, End> {
    Ok(ctx.read_or_raise::<[u8; 1]>(sid.wrapping_add(1))?.map(|[count]| count))
}

/// 番地 `sid` へ SID のバイト `bytes` を、Windows と同じく部分の数から書く。
///
/// # 契約
/// - 拒む: 触れない番地は、部分の数の番地 (`sid` の次) の access violation の返事。kome の失敗は `End`
/// - 後: `bytes` の全てを書く @test(sake::guests rawptr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 部分の数を書いた後で止まる
///
/// 篩型で絞らない: バイトはどの長さでも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va, &[u8]) -> Result<Result<(), Reply>, End>)]
pub(in crate::win::advapi32) fn place_sid(ctx: &mut Ctx<'_, '_, Advapi32>, sid: Va, bytes: &[u8]) -> Result<Result<(), Reply>, End> {
    if let Err(reply) = ctx.write_or_raise(sid.wrapping_add(1), bytes.get(1..2).unwrap_or_default())? {
        return Ok(Err(reply));
    }
    ctx.write_or_raise(sid, bytes)
}

/// 部分の数 `count` の SID の大きさ (ゲストへ返す値)。
///
/// # 契約
/// - 拒む: なし
/// - 後: [`sid_len`] と同じ値 @kani(sid_places)
#[flux_rs::spec(fn(u8) -> u32{v: v >= 8})]
pub(in crate::win::advapi32) fn bytes_needed(count: u8) -> u32 {
    u32::from(count).saturating_mul(4).saturating_add(8)
}

/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: [`valid`] な SID なら TRUE (最後のエラーは変えない)。他は (NULL も読めない SID も) ERROR_INVALID_SID で FALSE @test(sake::guests sids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va,)) -> Result<Reply, End>)]
fn is_valid_sid(ctx: &mut Ctx<'_, '_, Advapi32>, (sid,): (Va,)) -> Result<Reply, End> {
    if read_valid(ctx, sid)?.is_some() {
        return Ok(Reply::Return(TRUE));
    }
    ctx.fail(WinError::INVALID_SID, FALSE)
}

/// # 契約
/// - 拒む: 読めない SID は access violation の返事
/// - 後: 部分の数の言う大きさ (正しいかは見ない)。最後のエラーを 0 にする @test(sake::guests sids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va,)) -> Result<Reply, End>)]
fn get_length_sid(ctx: &mut Ctx<'_, '_, Advapi32>, (sid,): (Va,)) -> Result<Reply, End> {
    let count = match part_count(ctx, sid)? {
        Ok(count) => count,
        Err(reply) => return Ok(reply),
    };
    ctx.fail(WinError::SUCCESS, bytes_needed(count))
}

/// # 契約
/// - 拒む: 触れない番地は access violation の返事
/// - 後: 入れ物の大きさ `room` に収まれば写して TRUE (正しいかは見ず、最後のエラーは変えない)。収まらなければ何も書かずに ERROR_INSUFFICIENT_BUFFER で FALSE @test(sake::guests sids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, Va, Va)) -> Result<Reply, End>)]
fn copy_sid(ctx: &mut Ctx<'_, '_, Advapi32>, (room, to, from): (u32, Va, Va)) -> Result<Reply, End> {
    let bytes = match read_sid(ctx, from)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    if !u32::try_from(bytes.len()).is_ok_and(|len| len <= room) {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE);
    }
    if let Err(reply) = ctx.write_or_raise(to, &bytes)? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 読めない SID は access violation の返事
/// - 後: 版・部分の数・権限・部分が全て同じなら TRUE、他は FALSE (正しいかは見ない)。どちらも最後のエラーを 0 にする @test(sake::guests sids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va)) -> Result<Reply, End>)]
fn equal_sid(ctx: &mut Ctx<'_, '_, Advapi32>, (one, two): (Va, Va)) -> Result<Reply, End> {
    // 版と部分の数を先に比べ、違えば残りに触れない。
    let mut heads = [[0u8; 2]; 2];
    for (head, sid) in heads.iter_mut().zip([one, two]) {
        match ctx.read_or_raise::<[u8; 2]>(sid)? {
            Ok(bytes) => *head = bytes,
            Err(reply) => return Ok(reply),
        }
    }
    let [first, second] = heads;
    if first != second {
        return ctx.fail(WinError::SUCCESS, FALSE);
    }
    let one = match read_sid(ctx, one)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let two = match read_sid(ctx, two)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    ctx.fail(WinError::SUCCESS, if one == two { TRUE } else { FALSE })
}

/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: 権限の番地 (先頭から 2 バイト)。SID を読まずに、最後のエラーを 0 にする @test(sake::guests sids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32,)) -> Result<Reply, End>)]
fn get_sid_identifier_authority(ctx: &mut Ctx<'_, '_, Advapi32>, (sid,): (u32,)) -> Result<Reply, End> {
    ctx.fail(WinError::SUCCESS, sid.wrapping_add(2))
}

/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: 部分 `index` の番地 ([`part_at`])。SID を読まず、数を超える番号も断らずに、最後のエラーを 0 にする @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests tokenlevel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32)) -> Result<Reply, End>)]
fn get_sid_sub_authority(ctx: &mut Ctx<'_, '_, Advapi32>, (sid, index): (u32, u32)) -> Result<Reply, End> {
    ctx.fail(WinError::SUCCESS, sid.wrapping_add(part_at(index)))
}

/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: 部分の数の番地 (先頭から 1 バイト)。SID を読まずに、最後のエラーを 0 にする @test(sake::guests sids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32,)) -> Result<Reply, End>)]
fn get_sid_sub_authority_count(ctx: &mut Ctx<'_, '_, Advapi32>, (sid,): (u32,)) -> Result<Reply, End> {
    ctx.fail(WinError::SUCCESS, sid.wrapping_add(1))
}
