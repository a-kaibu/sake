//! ntdll の関数。Rust の標準ライブラリなどが、kernel32 を通さずに呼ぶ読み書き。
//!
//! 読み書きは kernel32 の ReadFile・WriteFile と同じ転送で、結果の伝え方だけが違う ([`Report::Status`]): 最後のエラーを変えず、
//! IO_STATUS_BLOCK へ NTSTATUS と転送量を書いて NTSTATUS を返す。Windows の答えは guest/ntio.golden で測った。

pub mod cases;

use sake_save::Save;

use crate::end::End;
use sake_cpu::exec::Access;

use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{DataLength, Passed};
use crate::win::cases::NtdllCase;
use crate::win::ctx::Ctx;
use crate::win::error::status;
use crate::win::handles::Handle;
use crate::win::kernel32::{self, Kernel32};

/// ntdll が自分で持つ状態は無い (読み書きの状態は kernel32 のファイルとスレッド)。
#[derive(Debug, Default, Save)]
pub struct Ntdll {}

impl crate::win::ctx::SetsLastError for Ntdll {}

/// この DLL の関数の表。
pub(in crate::win) static TABLES: &[&[Api]] = &[&APIS];

/// 読み書きと、NTSTATUS からエラーへの写し。
static APIS: [Api; 3] = [
    api!(Ntdll, "NtReadFile", nt_read_file),
    api!(Ntdll, "NtWriteFile", nt_write_file),
    api!(Ntdll, "RtlNtStatusToDosError", rtl_nt_status_to_dos_error),
];

/// `NtReadFile`・`NtWriteFile` の引数: ハンドル、イベント、APC の関数と引数、IO_STATUS_BLOCK、バッファ、長さ、ByteOffset、Key。
type Transferred = (Handle, Handle, Va, Va, Va, Va, DataLength, Va, Va);

/// `NtReadFile`。
fn nt_read_file(ctx: &mut Ctx<'_, '_, Ntdll>, args: Transferred) -> Result<Reply, End> {
    transfer(ctx, "NtReadFile", args, Access::Write)
}

/// `NtWriteFile`。
fn nt_write_file(ctx: &mut Ctx<'_, '_, Ntdll>, args: Transferred) -> Result<Reply, End> {
    transfer(ctx, "NtWriteFile", args, Access::Read)
}

/// 同期の読み書き。`buffer_access` が書き込みなら読み、読み出しなら書く。
///
/// # 契約
/// - 拒む: イベント・APC・ByteOffset・Key のどれかを渡す呼び出しは Windows で測っていない。[`kernel32::file::nt_transfer`] の拒むもの
/// - 後: [`kernel32::file::nt_transfer`] の答え @test(sake::guests ntio::the_default_host_matches_windows) @test(sake::guests x64ntio::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送の途中で止まる
fn transfer(ctx: &mut Ctx<'_, '_, Ntdll>, api: &'static str, (handle, event, apc, apc_context, block, buffer, len, offset, key): Transferred, buffer_access: Access) -> Result<Reply, End> {
    if event.0 != 0 || [apc, apc_context, offset, key].iter().any(|given| given.get() != 0) {
        return Err(unsupported(api, NtdllCase::AsynchronousTransfer));
    }
    let at = ctx.at();
    let (win, env) = ctx.whole();
    kernel32::file::nt_transfer(&mut Ctx::<Kernel32>::new(win, env, at), api, [handle.0, buffer.get(), len.0], buffer_access, block)
}

/// `RtlNtStatusToDosError`。
///
/// # 契約
/// - 拒む: 対応の分からない NTSTATUS
/// - 後: [`status::dos_error`] の番号。最後のエラーは変えない @test(sake::guests ntio::the_default_host_matches_windows)
fn rtl_nt_status_to_dos_error(_: &mut Ctx<'_, '_, Ntdll>, (code,): (Passed,)) -> Result<Reply, End> {
    let error = status::dos_error(code.0).ok_or(unsupported("RtlNtStatusToDosError", NtdllCase::UnknownStatus))?;
    Ok(Reply::Return(error.number()))
}
