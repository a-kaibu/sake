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
use crate::win::args::{DataLength, Number, Passed};
use crate::win::cases::NtdllCase;
use crate::win::ctx::Ctx;
use crate::win::error::status;
use crate::win::handles::Handle;
use crate::win::kernel32::{self, Kernel32};
use crate::win::kernel32::version::NT_VERSION;

/// ntdll が自分で持つ状態は無い (読み書きの状態は kernel32 のファイルとスレッド)。
#[derive(Debug, Default, Save)]
pub struct Ntdll {}

impl crate::win::ctx::SetsLastError for Ntdll {}

/// この DLL の関数の表。
pub(in crate::win) static TABLES: &[&[Api]] = &[&APIS];

/// 読み書きと、NTSTATUS からエラーへの写し。
static APIS: [Api; 5] = [
    api!(Ntdll, "NtReadFile", nt_read_file),
    api!(Ntdll, "NtWriteFile", nt_write_file),
    api!(Ntdll, "NtSetInformationFile", nt_set_information_file),
    api!(Ntdll, "RtlNtStatusToDosError", portable rtl_nt_status_to_dos_error),
    api!(Ntdll, "RtlGetNtVersionNumbers", portable rtl_get_nt_version_numbers),
];

/// FILE_INFORMATION_CLASS の FileBasicInformation。
const BASIC_INFORMATION: u32 = 4;

/// `NtSetInformationFile(ハンドル, IO_STATUS_BLOCK, 情報, 大きさ, 種類)`。
///
/// # 契約
/// - 拒む: FileBasicInformation の他の種類は `Unsupported`。[`kernel32::marks::nt_set_basic`] の拒むもの
/// - 後: [`kernel32::marks::nt_set_basic`] の答え @test(sake::guests ntbasic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 時刻を変えた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn nt_set_information_file(ctx: &mut Ctx<'_, '_, Ntdll>, (handle, block, info, length, class): (Handle, Va, Va, DataLength, Number)) -> Result<Reply, End> {
    const API: &str = "NtSetInformationFile";
    if class.0 != BASIC_INFORMATION {
        return Err(unsupported(API, NtdllCase::OtherInformationClass));
    }
    kernel32::marks::nt_set_basic(&mut ctx.base::<Kernel32>(), API, handle, (block, info, length.0))
}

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
    kernel32::file::nt_transfer(&mut ctx.base::<Kernel32>(), api, kernel32::file::Asked { handle, buffer, len: len.0 }, buffer_access, block)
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

/// ビルドの番号の上の 4 ビットに `RtlGetNtVersionNumbers` が足す印 (製品版の区別)。
const FREE_BUILD: u32 = 0xF000_0000;

/// `RtlGetNtVersionNumbers(大の番号, 小の番号, ビルドの番号)`。実行ファイルの manifest によらない本当の版を返す。
///
/// # 契約
/// - 拒む: 書けない番地は例外
/// - 後: NULL でない入れ物に [`NT_VERSION`] (ビルドの番号は上の 4 ビットに [`FREE_BUILD`]) を書く。最後のエラーは変えない @test(sake::guests ntversion::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ntdll>, (Va, Va, Va)) -> Result<Reply, End>)]
fn rtl_get_nt_version_numbers(ctx: &mut Ctx<'_, '_, Ntdll>, (major, minor, build): (Va, Va, Va)) -> Result<Reply, End> {
    let [major_number, minor_number, build_number] = NT_VERSION;
    for (address, value) in [(major, major_number), (minor, minor_number), (build, build_number | FREE_BUILD)] {
        if address.get() != 0 && let Err(reply) = ctx.write_or_raise(address, &value.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(0))
}
