//! プロセスとスレッドの CPU の割り当て (kernel32 の `OpenProcess`・`GetProcessAffinityMask`・`SetProcessAffinityMask`・
//! `SetThreadAffinityMask`・`SetThreadIdealProcessor`)。
//!
//! 吉里吉里2 は起動の初めに自分のプロセスを PROCESS_QUERY_INFORMATION で開いて割り当てを問い、止めて作った
//! スレッドを最初の CPU に固めてから動かす。sake が見せる CPU は、Windows 実機 (CI の windows-2025) と同じ 4 つ
//! (guest/affinity.golden の `ask.pseudo`)。スレッドの進め方は割り当てで変わらないので、マスクと望みの CPU
//! は覚えて返すだけ ([`sake_kernel32_core::thread::calls`])。
//! 開けるプロセスは自分だけ。

use sake::win::portable::AffinityMask;
use sake::win::portable::WordOut;
use sake::win::cases::Kernel32Case;
use sake::win::{Reply, abi};
use sake::win::abi::Guest;
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::error::WinError;
use sake::win::handles::Handle;
use crate::whom::{Right, target_of};
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::roster::roster;
use sake_kernel32_core::thread::calls::open_process;
use sake_kernel32_core::thread::calls::placing::{set_thread_affinity_mask, set_thread_ideal_processor};
use sake::win::kernel32::affinity::{Mask, PROCESSORS};

/// CPU の割り当ての関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "OpenProcess", pure(roster) open_process),
    api!(Kernel32, "GetProcessAffinityMask", portable get_process_affinity_mask),
    api!(Kernel32, "SetProcessAffinityMask", portable set_process_affinity_mask),
    api!(Kernel32, "SetThreadAffinityMask", pure(roster) set_thread_affinity_mask),
    api!(Kernel32, "SetThreadIdealProcessor", narrow pure(roster) set_thread_ideal_processor),
];

pub use sake_kernel32_core::thread::calls::ALL_ACCESS;

/// # 契約
/// - 拒む: PROCESS_QUERY_INFORMATION の無いプロセスのハンドル、レジストリのキーのハンドル、書けない出力先なら `Unsupported`
/// - 後: 現在のプロセスの疑似ハンドル・開いたプロセス・子のプロセス (終わったものも) のハンドルなら、プロセスのマスクとシステムのマスク ([`PROCESSORS`]) を書いて TRUE で最後のエラーを変えない。他のハンドル (スレッドの疑似ハンドル・閉じたハンドルを含む) は ERROR_INVALID_HANDLE で FALSE、出力先は書かない (guest/affinity.golden) @test(sake::translated guest::affinity::the_translated_run_matches_windows) @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 一つ目のマスクを書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, WordOut, WordOut)) -> Result<Reply, End>)]
fn get_process_affinity_mask(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, process_out, system_out): (Handle, WordOut, WordOut)) -> Result<Reply, End> {
    const API: &str = "GetProcessAffinityMask";
    let process = match target_of(ctx, API, handle.0, Right::Query)? {
        Ok(target) => target.process(ctx),
        Err(error) => return ctx.fail(error, FALSE),
    };
    let mask = ctx.process_affinity(process)?.value();
    abi::write_bytes(ctx.process(), ctx.env(), process_out.at(), &process_out.encoded(mask))
        .and_then(|()| abi::write_bytes(ctx.process(), ctx.env(), system_out.at(), &system_out.encoded(PROCESSORS)))
        .or_unsupported(API, Kernel32Case::UnwritableOut)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: レジストリのキーのハンドルなら `Unsupported`、状態の無いプロセスなら内部の不変条件の違反
/// - 後: 0 のマスクは ERROR_INVALID_PARAMETER、プロセスでないハンドルは ERROR_INVALID_HANDLE、PROCESS_SET_INFORMATION の無いハンドルは ERROR_ACCESS_DENIED、[`PROCESSORS`] の外のビットを含むマスクは ERROR_INVALID_PARAMETER、終わった子は ERROR_ACCESS_DENIED の順に調べて FALSE で何も変えない。他はプロセスと全てのスレッドのマスクを `mask` にして TRUE で、最後のエラーを変えない @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, AffinityMask)) -> Result<Reply, End>)]
fn set_process_affinity_mask(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, mask): (Handle, AffinityMask)) -> Result<Reply, End> {
    if mask.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let process = match target_of(ctx, "SetProcessAffinityMask", handle.0, Right::Set)? {
        Ok(target) => target.process(ctx),
        Err(error) => return ctx.fail(error, FALSE),
    };
    let Some(mask) = u32::try_from(mask.0).ok().and_then(Mask::of) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    if process != ctx.process() && ctx.process_exit_code(process)?.is_some() {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    ctx.confine_process(process, mask)?;
    Ok(Reply::Return(TRUE))
}

