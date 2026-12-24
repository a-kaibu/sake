//! SID とトークンの所属 (advapi32 の `AllocateAndInitializeSid`・`CheckTokenMembership`・`FreeSid`・`GetSidSubAuthority`)。
//!
//! sake のプロセスのトークンは、Windows 実機 808 の管理者に上げていない普段の利用者 (UAC の分けたトークン) と同じ所属を見せる
//! (guest/sidcheck.golden): 組み込みの Users (S-1-5-32-545) には入り、Administrators (S-1-5-32-544、拒むためだけの組) と
//! Power Users (S-1-5-32-547) には入らない。他の SID の所属は測っていない。
//!
//! SID はプロセスのヒープに置く (8 バイトの頭と部分ごとの 4 バイト。Windows の RtlLengthRequiredSid と同じ大きさ)。

pub(super) mod known;
pub(super) mod memory;
#[cfg(kani)]
mod proofs;
pub(super) mod text;

use crate::win::handles::Handle as KernelHandle;
use crate::win::args::{Index, SidParts, SubAuthority};
use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::advapi32::Advapi32;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Advapi32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::Reply;

/// SID とトークンの関数。
pub static APIS: [Api; 4] = [
    api!(Advapi32, "AllocateAndInitializeSid", typed allocate_and_initialize_sid),
    api!(Advapi32, "CheckTokenMembership", typed check_token_membership),
    api!(Advapi32, "FreeSid", typed free_sid),
    api!(Advapi32, "GetSidSubAuthority", typed get_sid_sub_authority),
];

/// SID の版 (SID_REVISION)。
const REVISION: u8 = 1;
/// AllocateAndInitializeSid が受け取る部分の数の上限。
const MOST_PARTS: u8 = 8;
/// SECURITY_NT_AUTHORITY。
const NT_AUTHORITY: [u8; 6] = [0, 0, 0, 0, 0, 5];
/// SECURITY_BUILTIN_DOMAIN_RID。
const BUILTIN: u32 = 32;
/// sake の機械の SID の、権限 5 の後の部分 (S-1-5-21-1935655697-854245398-1177238915)。Windows では入れるたびに違う。
const MACHINE: [u32; 4] = [21, 1_935_655_697, 854_245_398, 1_177_238_915];
/// SID の頭 (版・部分の数・権限) の大きさ。
const HEAD: usize = 8;

/// 部分の数 `count` の SID の大きさ (バイト)。
///
/// # 契約
/// - 後: 頭の 8 バイトと部分ごとの 4 バイト @kani(advapi_sid_layout)
///
/// 篩型で絞らない: 数はどの値でも (掛けて足すだけ)
#[flux_rs::spec(fn(u8) -> usize)]
pub(super) fn sid_len(count: u8) -> usize {
    HEAD.saturating_add(usize::from(count).saturating_mul(4))
}

/// 権限 `authority` と部分 `parts` の初めの `count` 個の SID のバイト (前から [`sid_len`] バイト)。
///
/// # 契約
/// - 拒む: `count` が 8 を超えれば `None` (Windows 実機は ERROR_INVALID_SID、guest/sidcheck.golden の count9)
/// - 後: 版 1・数・権限 6 バイト・部分 (little endian) の並び (guest/sidcheck.golden の bytes、count0) @kani(advapi_sid_layout) @test(sake::guests sidcheck::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (並べるだけ)
#[flux_rs::spec(fn([u8; 6], u8, [u32; 8]) -> Option<[u8; 40]>)]
fn sid_bytes(authority: [u8; 6], count: u8, parts: [u32; 8]) -> Option<[u8; 40]> {
    if count > MOST_PARTS {
        return None;
    }
    let mut bytes = [0u8; 40];
    let [a0, a1, a2, a3, a4, a5] = authority;
    let head = [REVISION, count, a0, a1, a2, a3, a4, a5];
    for (slot, byte) in bytes.iter_mut().zip(head.into_iter().chain(parts.into_iter().flat_map(u32::to_le_bytes))) {
        *slot = byte;
    }
    Some(bytes)
}

/// 頭が `head`、初めの二つの部分が `first`・`second` の SID に、sake のトークンが入るか (`elevated` は管理者に上げたプロセスか)。
///
/// # 契約
/// - 拒む: 組み込みの Administrators・Users・Power Users の他は (測っていない) `None`。上げたプロセスは Administrators の他は `None`
/// - 後: 上げていなければ Users は `true`、Administrators (拒むためだけの組) と Power Users は `false` (guest/sidcheck.golden の check)。
///   上げていれば Administrators は `true` (guest/runas.golden の child admins) @kani(advapi_token_member) @test(sake::guests sidcheck::the_default_host_matches_windows) @test(sake::guests runas::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn([u8; 8], u32, u32, bool) -> Option<bool>)]
const fn token_member(head: [u8; 8], first: u32, second: u32, elevated: bool) -> Option<bool> {
    let [revision, count, a0, a1, a2, a3, a4, a5] = head;
    let [n0, n1, n2, n3, n4, n5] = NT_AUTHORITY;
    let builtin = revision == REVISION && count == 2 && a0 == n0 && a1 == n1 && a2 == n2 && a3 == n3 && a4 == n4 && a5 == n5 && first == BUILTIN;
    if !builtin {
        return None;
    }
    match (second, elevated) {
        (544, true) | (545, false) => Some(true),
        (544 | 547, false) => Some(false),
        _ => None,
    }
}

/// `AllocateAndInitializeSid(権限, 部分の数, 部分 0..7, SID の出力先)`。
///
/// # 契約
/// - 拒む: 読めない権限、書けない出力先、ヒープが尽きたら `Unsupported`
/// - 後: 部分の数が 8 以下なら [`sid_bytes`] をプロセスのヒープの [`sid_len`] バイトのブロックに置き、その番地を書いて TRUE で最後のエラーを変えない (数 0 も)。8 を超えれば出力先を書かずに FALSE と ERROR_INVALID_SID (guest/sidcheck.golden) @test(sake::guests sidcheck::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, SidParts, SubAuthority, SubAuthority, SubAuthority, SubAuthority, SubAuthority, SubAuthority, SubAuthority, SubAuthority, Va)) -> Result<Reply, End>)]
fn allocate_and_initialize_sid(
    ctx: &mut Ctx<'_, '_, Advapi32>,
    (authority_at, count, s0, s1, s2, s3, s4, s5, s6, s7, sid_out): (Va, SidParts, SubAuthority, SubAuthority, SubAuthority, SubAuthority, SubAuthority, SubAuthority, SubAuthority, SubAuthority, Va),
) -> Result<Reply, End> {
    const API: &str = "AllocateAndInitializeSid";
    // 部分の数は BYTE の引数 (積んだ 4 バイトの下の 1 バイト)。
    let [count, ..] = count.0.to_le_bytes();
    let mut authority = [0u8; 6];
    abi::read_into(ctx.process(), ctx.env(), authority_at, &mut authority).or_unsupported(API, Advapi32Case::UnreadableArgs)?;
    let Some(bytes) = sid_bytes(authority, count, [s0.0, s1.0, s2.0, s3.0, s4.0, s5.0, s6.0, s7.0]) else {
        return ctx.fail(WinError::INVALID_SID, FALSE);
    };
    let len = sid_len(count);
    let size = u32::try_from(len).map_err(|_| unsupported(API, Advapi32Case::HeapExhausted))?;
    let block = super::needs::heap_block(ctx, size)?.ok_or(unsupported(API, Advapi32Case::HeapExhausted))?;
    let written = bytes.get(..len).ok_or(unsupported(API, Advapi32Case::HeapExhausted))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), written).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
    abi::write_u32(ctx.process(), ctx.env(), sid_out, block).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
    Ok(Reply::Return(TRUE))
}

/// `CheckTokenMembership(トークン, SID, 入るかの出力先)`。
///
/// # 契約
/// - 拒む: NULL でないトークン、読めない SID・書けない出力先、[`token_member`] が断る SID なら `Unsupported`
/// - 後: 今のスレッドのトークン (NULL) が SID に入るか ([`token_member`]) を書いて TRUE で、最後のエラーを変えない (guest/sidcheck.golden の check) @test(sake::guests sidcheck::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (KernelHandle, Va, Va)) -> Result<Reply, End>)]
fn check_token_membership(ctx: &mut Ctx<'_, '_, Advapi32>, (token, sid, member_out): (KernelHandle, Va, Va)) -> Result<Reply, End> {
    const API: &str = "CheckTokenMembership";
    if token.0 != 0 {
        return Err(unsupported(API, Advapi32Case::OtherToken));
    }
    let mut bytes = [0u8; 16];
    abi::read_into(ctx.process(), ctx.env(), sid, &mut bytes).or_unsupported(API, Advapi32Case::UnreadableArgs)?;
    let [h0, h1, h2, h3, h4, h5, h6, h7, f0, f1, f2, f3, t0, t1, t2, t3] = bytes;
    let member = token_member([h0, h1, h2, h3, h4, h5, h6, h7], u32::from_le_bytes([f0, f1, f2, f3]), u32::from_le_bytes([t0, t1, t2, t3]), ctx.core().start.elevated)
        .ok_or(unsupported(API, Advapi32Case::UnmeasuredMembership))?;
    abi::write_u32(ctx.process(), ctx.env(), member_out, u32::from(member)).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
    Ok(Reply::Return(TRUE))
}

/// `FreeSid(SID)`。
///
/// # 契約
/// - 拒む: AllocateAndInitializeSid が作った大きさのヒープのブロックでなければ `Unsupported`
/// - 後: ブロックを返して NULL を返し、最後のエラーを変えない (guest/sidcheck.golden の free) @test(sake::guests sidcheck::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 大きさを確かめた使っているブロックの解放は断られない (断れば何も変えずに抜ける)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va,)) -> Result<Reply, End>)]
fn free_sid(ctx: &mut Ctx<'_, '_, Advapi32>, (sid,): (Va,)) -> Result<Reply, End> {
    const API: &str = "FreeSid";
    let size = super::needs::heap_size(ctx, sid.get()).ok_or(unsupported(API, Advapi32Case::NotAllocatedSid))?;
    let allocated = (0..=MOST_PARTS).any(|count| usize::try_from(size).is_ok_and(|size| size == sid_len(count)));
    if !allocated || !super::needs::heap_free(ctx, sid.get()) {
        return Err(unsupported(API, Advapi32Case::NotAllocatedSid));
    }
    Ok(Reply::Return(0))
}

/// 番地 `sid` の SID の、番号 `index` の部分の番地。
///
/// # 契約
/// - 後: 頭の 8 バイトと番号ごとの 4 バイトだけ先 (部分の数と番号は確かめず、番号 256 も丸めない) @kani(advapi_sub_authority) @test(sake::guests tokenlevel::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (番地は 32 ビットで回す)
#[flux_rs::spec(fn(u32, u32) -> u32)]
const fn sub_authority_at(sid: u32, index: u32) -> u32 {
    sid.wrapping_add(8).wrapping_add(index.wrapping_mul(4))
}

/// `GetSidSubAuthority(SID, 番号)`。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`sub_authority_at`] の番地を返し、最後のエラーを 0 にする (SID は読まない。guest/tokenlevel.golden の part*) @test(sake::guests tokenlevel::the_default_host_matches_windows) @test(sake::guests sids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Index)) -> Result<Reply, End>)]
fn get_sid_sub_authority(ctx: &mut Ctx<'_, '_, Advapi32>, (sid, index): (Va, Index)) -> Result<Reply, End> {
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(sub_authority_at(sid.get(), index.0)))
}
