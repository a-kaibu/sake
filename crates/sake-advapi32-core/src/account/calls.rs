//! 名前と SID の引き合いと特権の名前 (advapi32 の `LookupAccountSidA`・`W`・`LookupAccountNameA`・`W`・`LookupPrivilegeNameA`・`W`)。
//! 答えと入れ物の扱いは Windows 実機で測った (guest/accounts.golden、guest/rawptrk.golden)。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use sake_winapi::alloc::Blocks;
use sake_winapi::args::Psid;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::account::text::{name_at, this_machine};
use super::Account;
use crate::cases::Advapi32Case;
use crate::privilege;
use crate::sid::memory::part_count;
use crate::sid::{Head, len as sid_len, valid};

/// ERROR_NONE_MAPPED
const NONE_MAPPED: WinError = WinError::code::<1332>();
/// ERROR_NO_SUCH_PRIVILEGE
const NO_SUCH_PRIVILEGE: WinError = WinError::code::<1313>();
/// RPC_X_NULL_REF_POINTER
const NULL_REFERENCE: WinError = WinError::code::<1780>();

/// 最後のエラーを `error` にして FALSE。
const fn failed(error: WinError) -> Result<Answer, Halt> {
    Ok(Answer::fail(error, 0))
}

/// 呼んだプログラムのメモリ。
fn memory(machine: &mut dyn Blocks) -> Guest<'_> {
    let process = machine.process();
    Guest::new(machine, process)
}

/// 名前か SID の長さ。表の中身は短い。
fn length<T>(of: &[T]) -> Result<u32, Halt> {
    sake_num::len32(of.len()).ok_or_else(|| Halt::Refused(Advapi32Case::SizelessOut.into()))
}

/// 大きさを順に読む。
fn rooms(guest: &mut Guest<'_>, first: Va, second: Va) -> Result<(u32, u32), Halt> {
    let [first] = guest.words(first)?;
    let [second] = guest.words(second)?;
    Ok((first, second))
}

/// `LookupAccountSid(機械, SID, 名前, 名前の大きさ, 領域, 領域の大きさ, 種類)` の引数。
type SidArgs = (Va, Psid, Va, Va, Va, Va, Va);

/// 文字の形 `chars` の LookupAccountSid。
///
/// # 契約
/// - 拒む: 別の機械。触れない番地は `Fault`
/// - 後: 壊れた SID は ERROR_INVALID_PARAMETER、知らない SID は ERROR_NONE_MAPPED で大きさに触れない。名前か領域が入れ物に収まらなければ、両方の大きさに
///   0 を含めた長さを書いて ERROR_INSUFFICIENT_BUFFER。収まれば番地が NULL でない文字列を書き、長さと種類を書いて TRUE (最後のエラーは変えない)
///   @test(an_account_goes_through_its_sid) @test(sake::guests accounts::the_default_host_matches_windows)
fn lookup_account_sid(machine: &mut dyn Blocks, chars: Encoding, (system, sid, name, name_size, domain, domain_size, kind): SidArgs) -> Result<Answer, Halt> {
    this_machine(chars, machine, system)?;
    if sid.0 == 0 {
        return failed(WinError::INVALID_PARAMETER);
    }
    let mut guest = memory(machine);
    // 部分の数を版より先に読む。
    let count = part_count(&mut guest, sid)?;
    let [revision] = guest.read(Va::new(sid.0))?;
    if !valid(Head { revision, count }) {
        return failed(WinError::INVALID_PARAMETER);
    }
    let bytes = guest.read_vec(Va::new(sid.0), sid_len(count))?;
    let Some(account) = Account::by_sid(&bytes) else { return failed(NONE_MAPPED) };
    let (name_room, domain_room) = rooms(&mut guest, name_size, domain_size)?;
    let (name_length, domain_length) = (length(account.name.as_bytes())?, length(account.domain.as_bytes())?);
    if name_room <= name_length || domain_room <= domain_length {
        guest.write_words(name_size, &[name_length.saturating_add(1)])?;
        guest.write_words(domain_size, &[domain_length.saturating_add(1)])?;
        return failed(WinError::INSUFFICIENT_BUFFER);
    }
    guest.write_words(kind, &[account.kind.code()])?;
    for (at, text) in [(name, account.name), (domain, account.domain)] {
        if at.get() != 0 {
            guest.write(at, &chars.spelled(text))?;
        }
    }
    guest.write_words(name_size, &[name_length])?;
    guest.write_words(domain_size, &[domain_length])?;
    Ok(Answer::new(1))
}

/// `LookupAccountSidA`。
///
/// # 契約
/// - 拒む: [`lookup_account_sid`] と同じ
/// - 後: ANSI の [`lookup_account_sid`] @test(an_account_goes_through_its_sid) @test(sake::guests accounts::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn lookup_account_sid_a(machine: &mut dyn Blocks, args: SidArgs) -> Result<Answer, Halt> {
    lookup_account_sid(machine, Encoding::Ansi, args)
}

/// `LookupAccountSidW`。
///
/// # 契約
/// - 拒む: [`lookup_account_sid`] と同じ
/// - 後: UTF-16 の [`lookup_account_sid`] @test(an_account_goes_through_its_sid) @test(sake::guests accounts::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn lookup_account_sid_w(machine: &mut dyn Blocks, args: SidArgs) -> Result<Answer, Halt> {
    lookup_account_sid(machine, Encoding::Wide, args)
}

/// `LookupAccountName(機械, 名前, SID, SID の大きさ, 領域, 領域の大きさ, 種類)` の引数。
type NameArgs = (Va, Va, Psid, Va, Va, Va, Va);

/// 文字の形 `chars` の LookupAccountName。
///
/// # 契約
/// - 拒む: 別の機械。触れない番地は `Fault`
/// - 後: 知らない名前は ERROR_NONE_MAPPED で大きさに触れない。SID か領域が入れ物に収まらなければ、SID の大きさと 0 を含めた領域の長さを書いて
///   ERROR_INSUFFICIENT_BUFFER。収まれば SID と領域と領域の長さと種類を書いて TRUE (SID の大きさと最後のエラーは変えない)
///   @test(an_account_goes_through_its_sid) @test(sake::guests accounts::the_default_host_matches_windows)
fn lookup_account_name(machine: &mut dyn Blocks, chars: Encoding, (system, name, sid, sid_size, domain, domain_size, kind): NameArgs) -> Result<Answer, Halt> {
    this_machine(chars, machine, system)?;
    let mut guest = memory(machine);
    // NULL の名前は空の名前と同じ。
    let wanted = if name.get() == 0 { Some(String::new()) } else { name_at(chars, &mut guest, name)? };
    let Some(account) = wanted.as_deref().and_then(Account::by_name) else { return failed(NONE_MAPPED) };
    let (sid_room, domain_room) = rooms(&mut guest, sid_size, domain_size)?;
    let bytes = account.sid();
    let (needed, domain_length) = (length(&bytes)?, length(account.domain.as_bytes())?);
    if sid_room < needed || domain_room <= domain_length {
        guest.write_words(sid_size, &[needed])?;
        guest.write_words(domain_size, &[domain_length.saturating_add(1)])?;
        return failed(WinError::INSUFFICIENT_BUFFER);
    }
    guest.write(Va::new(sid.0), &bytes)?;
    guest.write(domain, &chars.spelled(account.domain))?;
    guest.write_words(domain_size, &[domain_length])?;
    guest.write_words(kind, &[account.kind.code()])?;
    Ok(Answer::new(1))
}

/// `LookupAccountNameA`。
///
/// # 契約
/// - 拒む: [`lookup_account_name`] と同じ
/// - 後: ANSI の [`lookup_account_name`] @test(an_account_goes_through_its_sid) @test(sake::guests accounts::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn lookup_account_name_a(machine: &mut dyn Blocks, args: NameArgs) -> Result<Answer, Halt> {
    lookup_account_name(machine, Encoding::Ansi, args)
}

/// `LookupAccountNameW`。
///
/// # 契約
/// - 拒む: [`lookup_account_name`] と同じ
/// - 後: UTF-16 の [`lookup_account_name`] @test(an_account_goes_through_its_sid) @test(sake::guests accounts::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn lookup_account_name_w(machine: &mut dyn Blocks, args: NameArgs) -> Result<Answer, Halt> {
    lookup_account_name(machine, Encoding::Wide, args)
}

/// `LookupPrivilegeName(機械, 番号の番地, 名前, 大きさ)` の引数。
type PrivilegeArgs = (Va, Va, Va, Va);

/// 文字の形 `chars` の LookupPrivilegeName。
///
/// # 契約
/// - 拒む: 別の機械。触れない番地は `Fault`
/// - 後: 特権の番号でなければ ERROR_NO_SUCH_PRIVILEGE で大きさに触れない。収まらなければ 0 を含めた長さを書いて ERROR_INSUFFICIENT_BUFFER。収まれば名前と
///   長さを書いて TRUE で最後のエラーは 0 @test(a_privilege_is_named) @test(sake::guests accounts::the_default_host_matches_windows)
fn lookup_privilege_name(machine: &mut dyn Blocks, chars: Encoding, (system, luid, name, size): PrivilegeArgs) -> Result<Answer, Halt> {
    // W 版でも機械の名前は同じに扱う (UTF-16)。
    this_machine(chars, machine, system)?;
    if luid.get() == 0 {
        return failed(NULL_REFERENCE);
    }
    let mut guest = memory(machine);
    let [low, high] = guest.words(luid)?;
    let Some(found) = privilege::name(low).filter(|_| high == 0) else { return failed(NO_SUCH_PRIVILEGE) };
    let [room] = guest.words(size)?;
    let found_length = length(found.as_bytes())?;
    if room <= found_length {
        guest.write_words(size, &[found_length.saturating_add(1)])?;
        return failed(WinError::INSUFFICIENT_BUFFER);
    }
    guest.write(name, &chars.spelled(found))?;
    guest.write_words(size, &[found_length])?;
    Ok(Answer::fail(WinError::SUCCESS, 1))
}

/// `LookupPrivilegeNameA`。
///
/// # 契約
/// - 拒む: [`lookup_privilege_name`] と同じ
/// - 後: ANSI の [`lookup_privilege_name`] @test(a_privilege_is_named) @test(sake::guests accounts::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn lookup_privilege_name_a(machine: &mut dyn Blocks, args: PrivilegeArgs) -> Result<Answer, Halt> {
    lookup_privilege_name(machine, Encoding::Ansi, args)
}

/// `LookupPrivilegeNameW`。
///
/// # 契約
/// - 拒む: [`lookup_privilege_name`] と同じ
/// - 後: UTF-16 の [`lookup_privilege_name`] @test(a_privilege_is_named) @test(sake::guests accounts::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn lookup_privilege_name_w(machine: &mut dyn Blocks, args: PrivilegeArgs) -> Result<Answer, Halt> {
    lookup_privilege_name(machine, Encoding::Wide, args)
}
