//! ローカルのセキュリティの方針を読み書きする関数 (`LsaOpenPolicy`・`LsaClose`・`LsaAddAccountRights`)。権利の計算とハンドルは
//! [`sake_advapi32_core::lsa`]。返すのは NTSTATUS で、最後のエラーは LsaOpenPolicy だけが 0 にする。

pub mod names;
pub(super) mod query;

use sake::end::End;
use sake::guest::{Ptr, Va};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{AccessMask, Number, Psid};
use sake::win::ctx::Ctx;
use sake::win::handles::Handle;
use sake::win::error::WinError;
use sake::win::portable::HandleOut;
use sake_advapi32_core::lsa::{Access, Asked, asked};

use crate::Advapi32;
use crate::cases::Advapi32Case;

/// LSA の関数。
pub static APIS: [Api; 3] = [
    api!(Advapi32, "LsaOpenPolicy", portable open_policy),
    api!(Advapi32, "LsaClose", portable close),
    api!(Advapi32, "LsaAddAccountRights", portable add_account_rights),
];

/// STATUS_SUCCESS。
const SUCCESS: u32 = 0;
/// STATUS_ACCESS_DENIED。
const ACCESS_DENIED: u32 = 0xC000_0022;
/// STATUS_INVALID_HANDLE。
const INVALID_HANDLE: u32 = 0xC000_0008;

/// `LsaOpenPolicy(SystemName, ObjectAttributes, DesiredAccess, PolicyHandle)`。
///
/// # 契約
/// - 拒む: 他の機械の名前、測っていない権利の組、書けない受け取り先は `Unsupported`、ハンドルの番号が尽きれば `End`
/// - 後: 開ければ新しいハンドルを書いて STATUS_SUCCESS、開けなければ 0 を書いて STATUS_ACCESS_DENIED @test(sake::guests lsapolicy::the_default_host_matches_windows) @test(sake::guests x64lsapolicy::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ハンドルを足した後で受け取り先に書けずに止まる
fn open_policy(ctx: &mut Ctx<'_, '_, Advapi32>, (system, _attributes, access, out): (Ptr, Ptr, AccessMask, HandleOut)) -> Result<Reply, End> {
    const API: &str = "LsaOpenPolicy";
    if system.near() != Some(Va::new(0)) {
        return Err(unsupported(API, Advapi32Case::OtherSystem));
    }
    let (status, handle) = match asked(access.0, ctx.core().start.elevated) {
        Asked::Granted => (SUCCESS, ctx.dll_mut().policies.open(Access(access.0)).ok_or(End::Limit(kome::Resource::Objects))?),
        Asked::Denied => (ACCESS_DENIED, 0),
        Asked::Unmeasured => return Err(unsupported(API, Advapi32Case::UnmeasuredPolicyAccess)),
    };
    abi::write_bytes(ctx.process(), ctx.env(), out.at(), &out.encoded(handle)).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(status))
}

/// `LsaClose(ObjectHandle)`。
///
/// # 契約
/// - 後: 開いているハンドルを閉じて STATUS_SUCCESS、他は STATUS_INVALID_HANDLE @test(sake::guests lsapolicy::the_default_host_matches_windows)
fn close(ctx: &mut Ctx<'_, '_, Advapi32>, (handle,): (Handle,)) -> Result<Reply, End> {
    Ok(Reply::Return(if ctx.dll_mut().policies.close(handle.0) { SUCCESS } else { INVALID_HANDLE }))
}

/// `LsaAddAccountRights(PolicyHandle, AccountSid, UserRights, CountOfRights)`。
///
/// # 契約
/// - 拒む: 管理者に上げたプロセスの開いたハンドル (方針の書き換え) は `Unsupported`
/// - 後: 開いていないハンドルは STATUS_INVALID_HANDLE、管理者に上げていないプロセスは STATUS_ACCESS_DENIED (docs/measured/lsa.md)
///   @test(sake::guests lsapolicy::the_default_host_matches_windows)
fn add_account_rights(ctx: &mut Ctx<'_, '_, Advapi32>, (handle, _account, _rights, _count): (Handle, Psid, Ptr, Number)) -> Result<Reply, End> {
    if !ctx.dll().policies.holds(handle.0) {
        Ok(Reply::Return(INVALID_HANDLE))
    } else if ctx.core().start.elevated {
        Err(unsupported("LsaAddAccountRights", Advapi32Case::PolicyWrite))
    } else {
        Ok(Reply::Return(ACCESS_DENIED))
    }
}
