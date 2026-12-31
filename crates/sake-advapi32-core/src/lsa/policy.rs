//! ポリシーのハンドルを開き、閉じ、アカウントに権利を足す関数 (`LsaOpenPolicy`・`LsaClose`・`LsaAddAccountRights`)。返すのは NTSTATUS で、
//! 最後のエラーは LsaOpenPolicy だけが 0 にする。

#[cfg(test)]
mod tests;

use sake_winapi::args::{AccessMask, Handle, Number, Psid};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Ptr, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::call::INVALID_HANDLE;
use super::{Access, Asked, Policies, asked};
use crate::cases::Advapi32Case;

/// STATUS_SUCCESS。
const SUCCESS: u32 = 0;
/// STATUS_ACCESS_DENIED。
const ACCESS_DENIED: u32 = 0xC000_0022;

/// ポリシーのハンドルの関数が借りるもの。
pub struct Policy<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 開いたポリシー。
    pub policies: &'a mut Policies,
    /// 管理者に上げたプロセスか。
    pub elevated: bool,
}

/// 理由 `case` で止まる。
fn refused(case: Advapi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// `LsaOpenPolicy(SystemName, ObjectAttributes, DesiredAccess, PolicyHandle)`。
///
/// # 契約
/// - 拒む: 他の機械の名前、測っていない権利の組、書けない受け取り先は `Refused`、ハンドルの番号が尽きれば `Exhausted`
/// - 後: 開ければ新しいハンドルを書いて STATUS_SUCCESS、開けなければ 0 を書いて STATUS_ACCESS_DENIED。最後のエラーは 0
///   @test(an_open_policy_is_closed_once) @test(sake::guests lsapolicy::the_default_host_matches_windows) @test(sake::guests x64lsapolicy::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn lsa_open_policy(Policy { mut guest, policies, elevated }: Policy<'_>, (system, _attributes, access, out): (Ptr, Ptr, AccessMask, HandleOut)) -> Result<Answer, Halt> {
    if system.near() != Some(Va::new(0)) {
        return Err(refused(Advapi32Case::OtherSystem));
    }
    let (status, handle) = match asked(access.0, elevated) {
        Asked::Granted => (SUCCESS, policies.open(Access(access.0)).ok_or(Halt::Exhausted(kome::Resource::Objects))?),
        Asked::Denied => (ACCESS_DENIED, 0),
        Asked::Unmeasured => return Err(refused(Advapi32Case::UnmeasuredPolicyAccess)),
    };
    refuse_fault(guest.write(out.at(), &out.encoded(handle)), Advapi32Case::UnwritableReceiver)?;
    Ok(Answer::fail(WinError::SUCCESS, status))
}

/// `LsaClose(ObjectHandle)`。
///
/// # 契約
/// - 後: 開いているハンドルを閉じて STATUS_SUCCESS、他は STATUS_INVALID_HANDLE @test(an_open_policy_is_closed_once) @test(sake::guests lsapolicy::the_default_host_matches_windows)
///
/// # Errors
///
/// 無い。
pub fn lsa_close(state: Policy<'_>, (handle,): (Handle,)) -> Result<Answer, Halt> {
    Ok(Answer::new(if state.policies.close(handle.0) { SUCCESS } else { INVALID_HANDLE }))
}

/// `LsaAddAccountRights(PolicyHandle, AccountSid, UserRights, CountOfRights)`。
///
/// # 契約
/// - 拒む: 管理者に上げたプロセスの開いたハンドル (方針の書き換え) は `Refused`
/// - 後: 開いていないハンドルは STATUS_INVALID_HANDLE、管理者に上げていないプロセスは STATUS_ACCESS_DENIED (docs/measured/lsa.md)
///   @test(an_open_policy_is_closed_once) @test(sake::guests lsapolicy::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn lsa_add_account_rights(state: Policy<'_>, (handle, _account, _rights, _count): (Handle, Psid, Ptr, Number)) -> Result<Answer, Halt> {
    if !state.policies.holds(handle.0) {
        Ok(Answer::new(INVALID_HANDLE))
    } else if state.elevated {
        Err(refused(Advapi32Case::PolicyWrite))
    } else {
        Ok(Answer::new(ACCESS_DENIED))
    }
}
