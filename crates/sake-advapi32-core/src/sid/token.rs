//! SID を割り当てる関数とトークンの所属 (advapi32 の `AllocateAndInitializeSid`・`CheckTokenMembership`・`FreeSid`)。
//!
//! sake のプロセスのトークンは、Windows 実機 808 の管理者に上げていない普段の利用者 (UAC の分けたトークン) と同じ所属を見せる
//! (guest/sidcheck.golden): 組み込みの Users (S-1-5-32-545) には入り、Administrators (S-1-5-32-544、拒むためだけの組) と
//! Power Users (S-1-5-32-547) には入らない。他の SID の所属は測っていない。
//!
//! SID はプロセスのヒープに置く (8 バイトの頭と部分ごとの 4 バイト。Windows の RtlLengthRequiredSid と同じ大きさ)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::alloc::Blocks;
use sake_winapi::args::{Handle, Psid, SidParts, SubAuthority};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::convert::{memory, placed};
use super::memory::parts as byte;
use super::{REVISION, len};
use crate::cases::Advapi32Case;

/// AllocateAndInitializeSid が受け取る部分の数の上限。
const MOST_PARTS: u8 = 8;
/// SECURITY_NT_AUTHORITY。
const NT_AUTHORITY: [u8; 6] = [0, 0, 0, 0, 0, 5];
/// SECURITY_BUILTIN_DOMAIN_RID。
const BUILTIN: u32 = 32;

/// 理由 `case` で止まる。
fn refused(case: Advapi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 権限 `authority` と部分 `parts` の初めの `count` 個の SID のバイト (前から [`len`] バイト)。
///
/// # 契約
/// - 拒む: `count` が 8 を超えれば `None` (Windows 実機は ERROR_INVALID_SID、guest/sidcheck.golden の count9)
/// - 後: 版 1・数・権限 6 バイト・部分 (little endian) の並び (guest/sidcheck.golden の bytes、count0) @kani(advapi_sid_layout) @test(sake::guests sidcheck::the_default_host_matches_windows)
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

/// `AllocateAndInitializeSid` の引数。
type Allocating = (Va, SidParts, SubAuthority, SubAuthority, SubAuthority, SubAuthority, SubAuthority, SubAuthority, SubAuthority, SubAuthority, WordOut);

/// `AllocateAndInitializeSid(権限, 部分の数, 部分 0..7, SID の出力先)`。
///
/// # 契約
/// - 拒む: 読めない権限、書けない出力先、尽きたヒープ
/// - 後: 部分の数が 8 以下なら [`sid_bytes`] をヒープの [`len`] バイトのブロックに置き、その番地を書いて TRUE で最後のエラーを変えない
///   (数 0 も)。8 を超えれば出力先を書かずに FALSE と ERROR_INVALID_SID (guest/sidcheck.golden)
///   @test(an_allocated_sid_is_freed_once) @test(sake::guests sidcheck::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn allocate_and_initialize_sid(
    machine: &mut dyn Blocks,
    (authority, count, s0, s1, s2, s3, s4, s5, s6, s7, out): Allocating,
) -> Result<Answer, Halt> {
    let count = byte(count);
    let authority = refuse_fault(memory(machine).read(authority), Advapi32Case::UnreadableArgs)?;
    let Some(bytes) = sid_bytes(authority, count, [s0.0, s1.0, s2.0, s3.0, s4.0, s5.0, s6.0, s7.0]) else {
        return Ok(Answer::fail(WinError::INVALID_SID, 0));
    };
    let written = bytes.get(..len(count)).ok_or_else(|| refused(Advapi32Case::HeapExhausted))?;
    let block = placed(machine, written)?;
    refuse_fault(memory(machine).write(out.at(), &out.encoded(block)), Advapi32Case::UnwritableReceiver)?;
    Ok(Answer::new(1))
}

/// 所属を問う関数の借りるもの。
pub struct Membership<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 管理者に上げたプロセスか。
    pub elevated: bool,
}

/// `CheckTokenMembership(トークン, SID, 入るかの出力先)`。
///
/// # 契約
/// - 拒む: NULL でないトークン、読めない SID、書けない出力先、[`token_member`] が断る SID
/// - 後: 今のスレッドのトークン (NULL) が SID に入るか ([`token_member`]) を書いて TRUE で、最後のエラーを変えない (guest/sidcheck.golden の
///   check) @test(only_builtin_groups_are_answered) @test(sake::guests sidcheck::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn check_token_membership(Membership { mut guest, elevated }: Membership<'_>, (token, sid, out): (Handle, Psid, Va)) -> Result<Answer, Halt> {
    if token.0 != 0 {
        return Err(refused(Advapi32Case::OtherToken));
    }
    let at = Va::new(sid.0);
    let head = refuse_fault(guest.read(at), Advapi32Case::UnreadableArgs)?;
    let [first, second] = refuse_fault(guest.words(Va::new(sid.0.wrapping_add(8))), Advapi32Case::UnreadableArgs)?;
    let member = token_member(head, first, second, elevated).ok_or_else(|| refused(Advapi32Case::UnmeasuredMembership))?;
    refuse_fault(guest.write_words(out, &[u32::from(member)]), Advapi32Case::UnwritableReceiver)?;
    Ok(Answer::new(1))
}

/// `FreeSid(SID)`。
///
/// # 契約
/// - 拒む: AllocateAndInitializeSid が作った大きさのヒープのブロックでないもの。何も変えない
/// - 後: ブロックを返して NULL を返し、最後のエラーを変えない (guest/sidcheck.golden の free) @test(an_allocated_sid_is_freed_once) @test(sake::guests sidcheck::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn free_sid(machine: &mut dyn Blocks, (sid,): (Psid,)) -> Result<Answer, Halt> {
    let size = machine.size(sid.0)?.and_then(|size| usize::try_from(size).ok());
    let allocated = (0..=MOST_PARTS).any(|count| size == Some(len(count)));
    if !allocated || !machine.give(sid.0)? {
        return Err(refused(Advapi32Case::NotAllocatedSid));
    }
    Ok(Answer::new(0))
}
