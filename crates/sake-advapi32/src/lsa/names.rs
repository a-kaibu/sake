//! 利用者と特権の名前を引く LSA の関数 (`LsaGetUserName`・`LsaLookupPrivilegeName`・`LsaNtStatusToWinError`・`LsaFreeMemory`)。
//! 答えの計算は [`sake_advapi32_core::lsa::names`]。

use sake::end::End;
use sake::guest::{Ptr, Va};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::Number;
use sake::win::ctx::Ctx;
use sake::win::error::{WinError, status::dos_error};
use sake::win::handles::Handle;
use sake::win::portable::WordOut;
use sake_advapi32_core::account::{MACHINE_NAME, USER_NAME};
use sake_advapi32_core::lsa::names::{Name, Pointers, privilege_name};

use super::{INVALID_HANDLE, SUCCESS};
use crate::Advapi32;
use crate::cases::Advapi32Case;

/// 名前を引く LSA の関数。
pub static APIS: [Api; 4] = [
    api!(Advapi32, "LsaGetUserName", portable get_user_name),
    api!(Advapi32, "LsaLookupPrivilegeName", portable lookup_privilege_name),
    api!(Advapi32, "LsaNtStatusToWinError", portable nt_status_to_win_error),
    api!(Advapi32, "LsaFreeMemory", portable free_memory),
];

/// 閉じたポリシーのハンドルを使ったときの RPC の NTSTATUS。
const CLOSED_CONTEXT: u32 = 0xC003_0004;

/// 名前のブロックを取って書き、番地を `out` に書く。
fn give(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, name: Name, out: WordOut) -> Result<(), End> {
    let pointers = if out.is_narrow() { Pointers::Narrow } else { Pointers::Wide };
    let exhausted = || unsupported(api, Advapi32Case::HeapExhausted);
    let size = name.block_size(pointers).ok_or_else(exhausted)?;
    let at = ctx.heap_alloc(size)?.ok_or_else(exhausted)?;
    let block = name.block(at, pointers).ok_or_else(exhausted)?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &block).or_unsupported(api, Advapi32Case::UnwritableReceiver)?;
    abi::write_bytes(ctx.process(), ctx.env(), out.at(), &out.encoded(at)).or_unsupported(api, Advapi32Case::UnwritableReceiver)
}

/// `LsaGetUserName(UserName, DomainName)`。
///
/// # 契約
/// - 拒む: 書けない受け取り先は `Unsupported`
/// - 後: 利用者の名前を書き、DomainName が NULL でなければ機械の名前も書いて STATUS_SUCCESS で、最後のエラーを 0 にする @test(sake::guests lsaname::the_default_host_matches_windows) @test(sake::guests x64lsaname::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で受け取り先に書けずに止まる
fn get_user_name(ctx: &mut Ctx<'_, '_, Advapi32>, (user, domain): (WordOut, WordOut)) -> Result<Reply, End> {
    const API: &str = "LsaGetUserName";
    give(ctx, API, Name(USER_NAME), user)?;
    if domain.at().get() != 0 {
        give(ctx, API, Name(MACHINE_NAME), domain)?;
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(SUCCESS))
}

/// `LsaLookupPrivilegeName(PolicyHandle, Value, Name)`。
///
/// # 契約
/// - 拒む: NULL でも開いたものでも閉じたものでもないハンドル、読めない番号、書けない受け取り先は `Unsupported`
/// - 後: NULL は STATUS_INVALID_HANDLE、閉じたハンドルは RPC の 0xC0030004 で受け取り先に触れない。引けなければ NULL を書いて [`privilege_name`] の NTSTATUS、引ければ名前を書いて STATUS_SUCCESS @test(sake::guests lsaname::the_default_host_matches_windows) @test(sake::guests x64lsaname::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で受け取り先に書けずに止まる
fn lookup_privilege_name(ctx: &mut Ctx<'_, '_, Advapi32>, (handle, luid, out): (Handle, Ptr, WordOut)) -> Result<Reply, End> {
    const API: &str = "LsaLookupPrivilegeName";
    let Some(access) = ctx.dll().policies.access(handle.0) else {
        return if handle.0 == 0 {
            Ok(Reply::Return(INVALID_HANDLE))
        } else if ctx.dll().policies.closed(handle.0) {
            Ok(Reply::Return(CLOSED_CONTEXT))
        } else {
            Err(unsupported(API, Advapi32Case::UnknownPolicy))
        };
    };
    let at = luid.near().ok_or_else(|| unsupported(API, Advapi32Case::UnreadableArgs))?;
    let mut bytes = [0; 8];
    abi::read_into(ctx.process(), ctx.env(), at, &mut bytes).or_unsupported(API, Advapi32Case::UnreadableArgs)?;
    match privilege_name(access, u64::from_le_bytes(bytes)) {
        Ok(name) => {
            give(ctx, API, Name(name), out)?;
            Ok(Reply::Return(SUCCESS))
        }
        Err(status) => {
            abi::write_bytes(ctx.process(), ctx.env(), out.at(), &out.encoded(0)).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
            Ok(Reply::Return(status))
        }
    }
}

/// `LsaNtStatusToWinError(Status)`。
///
/// # 契約
/// - 拒む: 写す先を測っていない NTSTATUS は `Unsupported`
/// - 後: `RtlNtStatusToDosError` のエラーを返し、最後のエラーは変えない @test(sake::guests lsaname::the_default_host_matches_windows)
fn nt_status_to_win_error(_ctx: &mut Ctx<'_, '_, Advapi32>, (status,): (Number,)) -> Result<Reply, End> {
    let error: WinError = dos_error(status.0).ok_or_else(|| unsupported("LsaNtStatusToWinError", Advapi32Case::UnmeasuredStatus))?;
    Ok(Reply::Return(error.number()))
}

/// `LsaFreeMemory(Buffer)`。
///
/// # 契約
/// - 拒む: NULL でもプロセスのヒープのブロックでもない番地は `Unsupported`
/// - 後: NULL とブロックは STATUS_SUCCESS (ブロックは返す) @test(sake::guests lsaname::the_default_host_matches_windows)
fn free_memory(ctx: &mut Ctx<'_, '_, Advapi32>, (buffer,): (Ptr,)) -> Result<Reply, End> {
    let at = buffer.near().ok_or_else(|| unsupported("LsaFreeMemory", Advapi32Case::ForeignMemory))?;
    if at.get() == 0 || ctx.heap_free(at.get()) { Ok(Reply::Return(SUCCESS)) } else { Err(unsupported("LsaFreeMemory", Advapi32Case::ForeignMemory)) }
}
