//! 利用者と特権の名前を引く LSA の関数 (`LsaGetUserName`・`LsaLookupPrivilegeName`・`LsaNtStatusToWinError`・`LsaFreeMemory`。Windows 実機
//! guest/lsaname.golden)。返す `LSA_UNICODE_STRING` は一つのブロックで、文字は構造体の直後にある。

#[cfg(test)]
mod tests;

use sake_winapi::alloc::{Allocate, Blocks};
use sake_winapi::args::{Handle, Number};
use sake_winapi::error::{WinError, status::dos_error};
use sake_winapi::guest::{Guest, Ptr};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::Access;
use super::blocks::Field;
use super::call::{Block, Lsa, Pending, finish, give, granted, point};
use crate::account::{MACHINE_NAME, USER_NAME};
use crate::cases::Advapi32Case;
use crate::privilege;

/// STATUS_SUCCESS。
const SUCCESS: u32 = 0;
/// POLICY_LOOKUP_NAMES。
const LOOKUP_NAMES: u32 = 0x0800;
/// STATUS_INVALID_SERVER_STATE (POLICY_LOOKUP_NAMES を持たないハンドルの名前引き)。
pub const INVALID_SERVER_STATE: u32 = 0xC000_00DC;
/// STATUS_NO_SUCH_PRIVILEGE。
pub const NO_SUCH_PRIVILEGE: u32 = 0xC000_0060;

/// 理由 `case` で止まる。
fn refused(case: Advapi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 権利 `access` のポリシーで引く、番号 `luid` の特権の名前。
///
/// # 契約
/// - 拒む: POLICY_LOOKUP_NAMES が無ければ [`INVALID_SERVER_STATE`]、特権の番号でなければ [`NO_SUCH_PRIVILEGE`]
/// - 後: [`privilege::name`] の名前 @test(sake-advapi32-core::lsa::names tests::a_privilege_is_named_only_with_the_lookup_right)
pub fn privilege_name(access: Access, luid: u64) -> Result<&'static str, u32> {
    if access.0 & LOOKUP_NAMES == 0 {
        return Err(INVALID_SERVER_STATE);
    }
    u32::try_from(luid).ok().and_then(privilege::name).ok_or(NO_SUCH_PRIVILEGE)
}

/// 名前 `name` の構造体のブロックを `out` へ渡す頼み。
fn named(out: WordOut, name: &str) -> Block {
    Block { out, fields: vec![Field::Text(Some(name.to_owned()))] }
}

/// 取れたブロックへ名前を書いて渡す。書けない受け取り先の答えは測っていない。
fn told(guest: Guest<'_>, next: Pending, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Pending>, Halt> {
    refuse_fault(finish(guest, next, reply), Advapi32Case::UnwritableReceiver)
}

/// `LsaGetUserName(UserName, DomainName)`。
///
/// 利用者の名前を書き、DomainName が NULL でなければ機械の名前も書いて STATUS_SUCCESS で、最後のエラーを 0 にする。
pub struct GetUserName;

impl Operation for GetUserName {
    type Args = (WordOut, WordOut);
    type State<'a> = Lsa<'a>;
    type Ask = Allocate;
    type Next = Pending;

    fn start(_: Lsa<'_>, (user, domain): Self::Args) -> Result<Step<Allocate, Pending>, Halt> {
        let mut blocks = vec![named(user, USER_NAME)];
        if domain.at().get() != 0 {
            blocks.push(named(domain, MACHINE_NAME));
        }
        give(blocks, SUCCESS, None)
    }

    fn resume(state: Lsa<'_>, next: Pending, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Pending>, Halt> {
        told(state.guest, next, reply)?;
        Ok(Step::Done(Answer::fail(WinError::SUCCESS, SUCCESS)))
    }
}

/// `LsaLookupPrivilegeName(PolicyHandle, Value, Name)`。
///
/// NULL のハンドルは STATUS_INVALID_HANDLE、閉じたハンドルは RPC の 0xC0030004 で受け取り先に触れない。引けなければ NULL を書いて
/// [`privilege_name`] の NTSTATUS、引ければ名前を書いて STATUS_SUCCESS。
pub struct LookupPrivilegeName;

impl Operation for LookupPrivilegeName {
    type Args = (Handle, Ptr, WordOut);
    type State<'a> = Lsa<'a>;
    type Ask = Allocate;
    type Next = Pending;

    fn start(mut state: Lsa<'_>, (handle, luid, out): Self::Args) -> Result<Step<Allocate, Pending>, Halt> {
        let access = match granted(state.policies, handle.0)? {
            Ok(access) => access,
            Err(status) => return Ok(Step::Done(Answer::new(status))),
        };
        let at = luid.near().ok_or_else(|| refused(Advapi32Case::UnreadableArgs))?;
        let luid = refuse_fault(state.guest.read(at), Advapi32Case::UnreadableArgs)?;
        match privilege_name(access, u64::from_le_bytes(luid)) {
            Ok(name) => give(vec![named(out, name)], SUCCESS, None),
            Err(status) => {
                refuse_fault(point(&mut state.guest, out, 0), Advapi32Case::UnwritableReceiver)?;
                Ok(Step::Done(Answer::new(status)))
            }
        }
    }

    fn resume(state: Lsa<'_>, next: Pending, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Pending>, Halt> {
        told(state.guest, next, reply)
    }
}

/// `LsaNtStatusToWinError(Status)`。
///
/// # 契約
/// - 拒む: 写す先を測っていない NTSTATUS は `Refused`
/// - 後: `RtlNtStatusToDosError` のエラーを返し、最後のエラーは変えない @test(a_status_becomes_its_error) @test(sake::guests lsaname::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn lsa_nt_status_to_win_error(_: Guest<'_>, (status,): (Number,)) -> Result<Answer, Halt> {
    let error = dos_error(status.0).ok_or_else(|| refused(Advapi32Case::UnmeasuredStatus))?;
    Ok(Answer::new(error.number()))
}

/// `LsaFreeMemory(Buffer)`。
///
/// # 契約
/// - 拒む: NULL でもプロセスのヒープのブロックでもない番地は `Refused`
/// - 後: NULL とブロックは STATUS_SUCCESS (ブロックは返す) @test(only_blocks_are_freed) @test(sake::guests lsaname::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn lsa_free_memory(blocks: &mut dyn Blocks, (buffer,): (Ptr,)) -> Result<Answer, Halt> {
    let foreign = || refused(Advapi32Case::ForeignMemory);
    let at = buffer.near().ok_or_else(foreign)?.get();
    if at == 0 || blocks.give(at)? { Ok(Answer::new(SUCCESS)) } else { Err(foreign()) }
}
