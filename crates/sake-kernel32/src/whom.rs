//! プロセスのハンドルを取る関数の、相手のプロセスの選び方 (`TerminateProcess`・`GetProcessAffinityMask`・`SetProcessAffinityMask`)。

use sake::end::End;
use sake::win::api::{CURRENT_PROCESS, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::Kernel32;
use sake_kernel32_core::thread::calls::processes::target;
pub use sake_kernel32_core::thread::calls::processes::{Right, Target};

/// `handle` がプロセスのハンドルか (権利は問わない)。
///
/// # 契約
/// - 後: 自分か子のプロセスのハンドルなら真 @test(sake::guests dpiafter4::the_default_host_matches_windows)
#[must_use]
pub fn is_process(ctx: &Ctx<'_, '_, Kernel32>, handle: u32) -> bool {
    matches!(ctx.core().handles.get(Handle(handle)), Some(Object::Process(_) | Object::ChildProcess(_)))
}

/// 関数 `api` に渡されたハンドル `handle` の、権利 `right` で触れるプロセス。
///
/// # 契約
/// - 拒む: [`target`](sake_kernel32_core::thread::calls::processes::target) の拒むハンドルは `api` の `Unsupported`
/// - 後: 現在のプロセスの疑似ハンドルは呼んだスレッドのプロセス、他は [`target`](sake_kernel32_core::thread::calls::processes::target) の答え @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
pub fn target_of(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, right: Right) -> Result<Result<Target, WinError>, End> {
    if handle == CURRENT_PROCESS {
        return Ok(Ok(Target::Own));
    }
    target(ctx.core().handles.get(Handle(handle)), right).map_err(|case| unsupported(api, case))
}
