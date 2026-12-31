//! メモリの中の SID を作り・調べ・写す関数 (advapi32 の `InitializeSid`・`IsValidSid`・`GetLengthSid`・`CopySid`・`EqualSid` など)。
//!
//! どれも呼び出し元のメモリだけを触る。Windows 実機 (guest/sids.golden) で、確かめるのは `InitializeSid` の部分の数と `IsValidSid`
//! だけで、長さ・場所・写し・等しさは、版と部分の数の壊れた SID にもそのまま答える。

#[cfg(test)]
mod tests;

use sake_winapi::args::{Capacity, Index, Psid, SidParts};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};

use super::{At, Head, MOST_SUB_AUTHORITIES, REVISION, len, size, sub_authority_at, valid};

/// BYTE の引数 (積んだ 4 バイトの下の 1 バイト)。
pub(super) const fn parts(count: SidParts) -> u8 {
    let [count, ..] = count.0.to_le_bytes();
    count
}

/// `sid` の正しい SID のバイト。確かめてから読む関数が使う。
///
/// # 契約
/// - 後: 全てを読めて [`valid`] ならそのバイト、そうでなければ (NULL も) `None` @test(a_copied_sid_is_the_same) @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// # Errors
///
/// 触れられないことの外の止まり方。
pub fn read_valid(guest: &mut Guest<'_>, sid: Psid) -> Result<Option<Vec<u8>>, Halt> {
    let at = Va::new(sid.0);
    let Ok([revision, count]) = guest.read(at).or_fault()? else { return Ok(None) };
    if !valid(Head { revision, count }) {
        return Ok(None);
    }
    Ok(guest.read_vec(at, len(count)).or_fault()?.ok())
}

/// `sid` の SID の部分の数。
///
/// # 契約
/// - 拒む: 触れない番地は、部分の数の番地 (`sid` の次) の `Fault`
/// - 後: 2 バイト目の値 @test(a_copied_sid_is_the_same) @test(sake::guests rawptr::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn part_count(guest: &mut Guest<'_>, sid: Psid) -> Result<u8, Halt> {
    let [count] = guest.read(Va::new(sid.0.wrapping_add(1)))?;
    Ok(count)
}

/// `sid` へ SID のバイト `bytes` を、Windows と同じく部分の数から書く。
///
/// # 契約
/// - 拒む: 触れない番地は、部分の数の番地 (`sid` の次) の `Fault`
/// - 後: `bytes` の全てを書く @test(a_copied_sid_is_the_same) @test(sake::guests rawptr::the_default_host_matches_windows)
pub(super) fn place(guest: &mut Guest<'_>, sid: Psid, bytes: &[u8]) -> Result<(), Halt> {
    if let Some(count) = bytes.get(1..2) {
        guest.write(Va::new(sid.0.wrapping_add(1)), count)?;
    }
    guest.write(Va::new(sid.0), bytes)
}

/// `sid` の SID のバイト (部分の数の言う長さ)。正しいかは見ない。
fn read(guest: &mut Guest<'_>, sid: Psid) -> Result<Vec<u8>, Halt> {
    let count = part_count(guest, sid)?;
    guest.read_vec(Va::new(sid.0), len(count))
}

/// `InitializeSid(SID, 権限, 部分の数)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`
/// - 後: 部分が 15 個まで (数は BYTE の引数) なら、版 1・数・権限の 8 バイトを書いて TRUE (部分には触れず、最後のエラーは変えない)。超えれば
///   何も書かずに ERROR_INVALID_PARAMETER で FALSE @test(a_begun_sid_has_its_head_only) @test(sake::guests sids::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn initialize_sid(mut guest: Guest<'_>, (sid, authority, count): (Psid, Va, SidParts)) -> Result<Answer, Halt> {
    let count = parts(count);
    if count > MOST_SUB_AUTHORITIES {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let [a0, a1, a2, a3, a4, a5] = guest.read(authority)?;
    place(&mut guest, sid, &[REVISION, count, a0, a1, a2, a3, a4, a5])?;
    Ok(Answer::new(1))
}

/// `GetSidLengthRequired(部分の数)`。
///
/// # 契約
/// - 後: 部分の数 (BYTE の引数) の SID の大きさ。上限を見ず、最後のエラーは変えない @test(places_are_told_without_reading) @test(sake::guests sids::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub fn get_sid_length_required(_guest: Guest<'_>, (count,): (SidParts,)) -> Result<Answer, Halt> {
    Ok(Answer::new(size(parts(count))))
}

/// `IsValidSid(SID)`。
///
/// # 契約
/// - 後: [`valid`] な SID なら TRUE (最後のエラーは変えない)。他は (NULL も読めない SID も) ERROR_INVALID_SID で FALSE @test(a_copied_sid_is_the_same) @test(sake::guests sids::the_default_host_matches_windows)
///
/// # Errors
///
/// 触れられないことの外の止まり方。
pub fn is_valid_sid(mut guest: Guest<'_>, (sid,): (Psid,)) -> Result<Answer, Halt> {
    Ok(if read_valid(&mut guest, sid)?.is_some() { Answer::new(1) } else { Answer::fail(WinError::INVALID_SID, 0) })
}

/// `GetLengthSid(SID)`。
///
/// # 契約
/// - 拒む: 読めない SID は `Fault`
/// - 後: 部分の数の言う大きさ (正しいかは見ない)。最後のエラーを 0 にする @test(a_copied_sid_is_the_same) @test(sake::guests sids::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_length_sid(mut guest: Guest<'_>, (sid,): (Psid,)) -> Result<Answer, Halt> {
    Ok(Answer::fail(WinError::SUCCESS, size(part_count(&mut guest, sid)?)))
}

/// `CopySid(入れ物の大きさ, 写す先, 写す元)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`
/// - 後: 入れ物の大きさに収まれば写して TRUE (正しいかは見ず、最後のエラーは変えない)。収まらなければ何も書かずに ERROR_INSUFFICIENT_BUFFER で
///   FALSE @test(a_copied_sid_is_the_same) @test(sake::guests sids::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn copy_sid(mut guest: Guest<'_>, (room, to, from): (Capacity, Psid, Psid)) -> Result<Answer, Halt> {
    let bytes = read(&mut guest, from)?;
    if !u32::try_from(bytes.len()).is_ok_and(|len| len <= room.0) {
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    }
    guest.write(Va::new(to.0), &bytes)?;
    Ok(Answer::new(1))
}

/// `EqualSid(一つ目, 二つ目)`。
///
/// # 契約
/// - 拒む: 読めない SID は `Fault`。版と部分の数が違えば残りに触れない
/// - 後: 版・部分の数・権限・部分が全て同じなら TRUE、他は FALSE (正しいかは見ない)。どちらも最後のエラーを 0 にする @test(sids_are_equal_when_their_bytes_are) @test(sake::guests sids::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn equal_sid(mut guest: Guest<'_>, (one, two): (Psid, Psid)) -> Result<Answer, Halt> {
    let first: [u8; 2] = guest.read(Va::new(one.0))?;
    let second: [u8; 2] = guest.read(Va::new(two.0))?;
    let same = first == second && read(&mut guest, one)? == read(&mut guest, two)?;
    Ok(Answer::fail(WinError::SUCCESS, u32::from(same)))
}

/// `GetSidIdentifierAuthority(SID)`。
///
/// # 契約
/// - 後: 権限の番地 (先頭から 2 バイト)。SID を読まずに、最後のエラーを 0 にする @test(places_are_told_without_reading) @test(sake::guests sids::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub const fn get_sid_identifier_authority(_guest: Guest<'_>, (sid,): (Psid,)) -> Result<Answer, Halt> {
    Ok(Answer::fail(WinError::SUCCESS, sid.0.wrapping_add(2)))
}

/// `GetSidSubAuthorityCount(SID)`。
///
/// # 契約
/// - 後: 部分の数の番地 (先頭から 1 バイト)。SID を読まずに、最後のエラーを 0 にする @test(places_are_told_without_reading) @test(sake::guests sids::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub const fn get_sid_sub_authority_count(_guest: Guest<'_>, (sid,): (Psid,)) -> Result<Answer, Halt> {
    Ok(Answer::fail(WinError::SUCCESS, sid.0.wrapping_add(1)))
}

/// `GetSidSubAuthority(SID, 番号)`。
///
/// # 契約
/// - 後: [`sub_authority_at`] の番地を返し、最後のエラーを 0 にする (SID は読まない。guest/tokenlevel.golden の part*) @test(places_are_told_without_reading) @test(sake::guests tokenlevel::the_default_host_matches_windows) @test(sake::guests sids::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub const fn get_sid_sub_authority(_guest: Guest<'_>, (sid, index): (Psid, Index)) -> Result<Answer, Halt> {
    Ok(Answer::fail(WinError::SUCCESS, sub_authority_at(At(sid.0), index.0)))
}
