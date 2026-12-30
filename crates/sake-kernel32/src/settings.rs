//! プロセスとスレッドの、覚えて答えるだけの設定 (kernel32 のエラーモード・優先度の種類・優先度の上げ方・スタックの保証・
//! 電源の要求)。
//!
//! 測った規則 (guest/procthr.golden):
//! - プロセスのエラーモードはどのビットも覚える。SEM_NOALIGNMENTFAULTEXCEPT (4) は一度立てると降りない。スレッドのエラーモードは
//!   0x8003 の中のビットだけで、他を含めば ERROR_INVALID_PARAMETER で何も変えない。
//! - スレッドのスタックの保証は、ページに切り上げた大きさが前より大きいときだけ増える。0 は問うだけ。
//! - 電源の要求は、ES_CONTINUOUS を含むときだけ覚える。知らないビットを含めば 0 と ERROR_INVALID_PARAMETER。
//!
//! sake のスレッドの進め方と画面はこれらで変わらないので、設定は覚えて答えるだけ。
//!
//! 処理は [`sake_kernel32_core::thread::settings::calls`] にある。

pub use sake_kernel32_core::thread::access::{Held, granted};
pub use sake_kernel32_core::thread::settings::calls::{QUERY_ANY, SET_INFORMATION};

use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::owners::owners;
use sake_kernel32_core::thread::access;
use sake_kernel32_core::thread::settings::calls::{
    get_current_thread_stack_limits, get_error_mode, get_process_priority_boost, get_thread_error_mode, get_thread_priority_boost, set_error_mode, set_process_priority_boost, set_thread_error_mode, set_thread_execution_state,
    set_thread_priority_boost, set_thread_stack_guarantee,
};

/// プロセスとスレッドの設定の関数。
pub static APIS: [Api; 11] = [
    api!(Kernel32, "SetErrorMode", pure(owners) set_error_mode),
    api!(Kernel32, "GetErrorMode", narrow pure(owners) get_error_mode),
    api!(Kernel32, "SetThreadErrorMode", narrow pure(owners) set_thread_error_mode),
    api!(Kernel32, "GetThreadErrorMode", narrow pure(owners) get_thread_error_mode),
    api!(Kernel32, "SetProcessPriorityBoost", narrow pure(owners) set_process_priority_boost),
    api!(Kernel32, "GetProcessPriorityBoost", narrow pure(owners) get_process_priority_boost),
    api!(Kernel32, "SetThreadPriorityBoost", narrow pure(owners) set_thread_priority_boost),
    api!(Kernel32, "GetThreadPriorityBoost", narrow pure(owners) get_thread_priority_boost),
    api!(Kernel32, "SetThreadExecutionState", narrow pure(owners) set_thread_execution_state),
    api!(Kernel32, "SetThreadStackGuarantee", pure(owners) set_thread_stack_guarantee),
    api!(Kernel32, "GetCurrentThreadStackLimits", pure(owners) get_current_thread_stack_limits),
];

/// 自分のプロセスを指すハンドル `handle` の権利。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `Unsupported`
/// - 後: 疑似ハンドルなら全ての権利、自分のプロセスのハンドルならそれを開いた権利、プロセスでなければ ERROR_INVALID_HANDLE @test(sake::guests procthr::the_default_host_matches_windows) @test(sake::guests othermem::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn own_access(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle) -> Result<Result<Held, WinError>, End> {
    access::own_access(handle, ctx.core().handles.get(handle)).map_err(|case| unsupported(api, case))
}

/// ハンドル `handle` が `right` のどれかの権利で指す、自分のプロセス。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `Unsupported`
/// - 後: 疑似ハンドルか、`right` のどれかを持つ自分のプロセスのハンドルなら `Ok`、権利が無ければ ERROR_ACCESS_DENIED、プロセスでなければ ERROR_INVALID_HANDLE @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// [`own_access`] の拒むもの。
pub fn own_process(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, right: u32) -> Result<Result<(), WinError>, End> {
    Ok(own_access(ctx, api, handle)?.and_then(|held| granted(held, right)))
}
