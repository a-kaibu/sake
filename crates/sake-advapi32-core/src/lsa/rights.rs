//! `LsaEnumerateAccountRights` (Windows 実機 guest/lsaquery.golden)。権利の一覧は測った SID のもの。

#[cfg(test)]
mod tests;

use sake_winapi::alloc::Allocate;
use sake_winapi::args::Handle;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::blocks::Field;
use super::call::{Block, Lsa, Pending, finish, give, granted, point};
use super::names::INVALID_SERVER_STATE;
use super::sids::read_sid;
use crate::cases::LsaCase;

/// POLICY_LOOKUP_NAMES。
const LOOKUP_NAMES: u32 = 0x0800;
/// STATUS_OBJECT_NAME_NOT_FOUND (権利を持たないアカウント)。
pub const NOT_FOUND: u32 = 0xC000_0034;

const USERS: &[&str] = &["SeChangeNotifyPrivilege", "SeIncreaseWorkingSetPrivilege", "SeInteractiveLogonRight", "SeNetworkLogonRight"];
const ADMINISTRATORS: &[&str] = &[
    "SeSecurityPrivilege",
    "SeBackupPrivilege",
    "SeRestorePrivilege",
    "SeSystemtimePrivilege",
    "SeShutdownPrivilege",
    "SeRemoteShutdownPrivilege",
    "SeTakeOwnershipPrivilege",
    "SeDebugPrivilege",
    "SeSystemEnvironmentPrivilege",
    "SeSystemProfilePrivilege",
    "SeProfileSingleProcessPrivilege",
    "SeIncreaseBasePriorityPrivilege",
    "SeLoadDriverPrivilege",
    "SeCreatePagefilePrivilege",
    "SeIncreaseQuotaPrivilege",
    "SeUndockPrivilege",
    "SeManageVolumePrivilege",
    "SeImpersonatePrivilege",
    "SeCreateGlobalPrivilege",
    "SeTimeZonePrivilege",
    "SeCreateSymbolicLinkPrivilege",
    "SeChangeNotifyPrivilege",
    "SeDelegateSessionUserImpersonatePrivilege",
    "SeInteractiveLogonRight",
    "SeNetworkLogonRight",
    "SeBatchLogonRight",
    "SeRemoteInteractiveLogonRight",
];
const EVERYONE: &[&str] = &["SeChangeNotifyPrivilege", "SeNetworkLogonRight"];
const SERVICE: &[&str] = &["SeImpersonatePrivilege", "SeCreateGlobalPrivilege"];

/// SID のバイト `sid` の持つ権利。
///
/// # 契約
/// - 拒む: 測っていない SID は `None`
/// - 後: 持たないと測った SID は空 @test(only_measured_accounts_answer)
#[must_use]
pub fn rights_of(sid: &[u8]) -> Option<&'static [&'static str]> {
    let (head, parts) = sid.split_first_chunk::<8>()?;
    let [_, _, 0, 0, 0, 0, 0, authority] = *head else { return None };
    match (authority, parts) {
        (5, [32, 0, 0, 0, 33, 2, 0, 0]) => Some(USERS),
        (5, [32, 0, 0, 0, 32, 2, 0, 0]) => Some(ADMINISTRATORS),
        (1, [0, 0, 0, 0]) => Some(EVERYONE),
        (5, [6, 0, 0, 0]) => Some(SERVICE),
        // SYSTEM と居ない別名。
        (5, [18, 0, 0, 0] | [32, 0, 0, 0, 231, 3, 0, 0]) => Some(&[]),
        _ => None,
    }
}

/// `LsaEnumerateAccountRights(PolicyHandle, AccountSid, UserRights, CountOfRights)`。
pub struct EnumerateAccountRights;

/// 一覧も数も無い答え。
fn nothing(guest: &mut Guest<'_>, (out, count): (WordOut, Va), status: u32) -> Result<Step<Allocate, Pending>, Halt> {
    point(guest, out, 0)?;
    guest.write(count, &0_u32.to_le_bytes())?;
    Ok(Step::Done(Answer::new(status)))
}

impl Operation for EnumerateAccountRights {
    type Args = (Handle, Handle, WordOut, Va);
    type State<'a> = Lsa<'a>;
    type Ask = Allocate;
    type Next = Pending;

    fn start(state: Lsa<'_>, (handle, sid, out, count): Self::Args) -> Result<Step<Allocate, Pending>, Halt> {
        let mut guest = state.guest;
        let granted = match granted(state.policies, handle.0)? {
            Ok(granted) => granted,
            Err(status) => return Ok(Step::Done(Answer::new(status))),
        };
        let unmeasured = || Halt::Refused(LsaCase::AccountRights.into());
        let sid = read_sid(&mut guest, Va::new(sid.0))?.ok_or_else(unmeasured)?;
        let rights = rights_of(&sid).ok_or_else(unmeasured)?;
        if rights.is_empty() {
            return nothing(&mut guest, (out, count), NOT_FOUND);
        }
        if granted.0 & LOOKUP_NAMES == 0 {
            return nothing(&mut guest, (out, count), INVALID_SERVER_STATE);
        }
        let fields = rights.iter().flat_map(|right| [Field::Text(Some((*right).to_owned())), Field::End]).collect();
        let total = rights.iter().fold(0_u32, |total, _| total.saturating_add(1));
        give(vec![Block { out, fields }], 0, Some((count, total)))
    }

    fn resume(state: Lsa<'_>, next: Pending, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Pending>, Halt> {
        finish(state.guest, next, reply)
    }
}
