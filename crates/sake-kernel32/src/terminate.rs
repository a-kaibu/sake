//! プロセスとスレッドを終わらせる関数と終了コード (kernel32 の `TerminateProcess`・`TerminateThread`・`GetExitCodeProcess`・
//! `GetExitCodeThread`・`RaiseFailFastException`) の表。処理は [`sake_kernel32_core::thread::calls::ending`] と
//! [`sake_kernel32_core::thread::calls::processes::ending`]・[`sake_kernel32_core::thread::calls::failfast`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::step::Guest;
use sake::win::kernel32::affinity_of::processes;
use sake::win::kernel32::endings::{process_endings, thread_endings};
use sake_kernel32_core::thread::calls::failfast::RaiseFailFast;
use sake_kernel32_core::thread::calls::ending::{TerminateThread, get_exit_code_thread};
use sake_kernel32_core::thread::calls::processes::ending::{TerminateProcess, get_exit_code_process};
use sake_kernel32_core::thread::leaving::Leaves;

use crate::leaving::Leavings;

/// 関数の表。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "TerminateProcess", step(process_endings, via Leavings) Leaves<TerminateProcess>),
    api!(Kernel32, "TerminateThread", step(thread_endings, via Leavings) Leaves<TerminateThread>),
    api!(Kernel32, "GetExitCodeProcess", pure(processes) get_exit_code_process),
    api!(Kernel32, "GetExitCodeThread", pure(thread_endings) get_exit_code_thread),
    api!(Kernel32, "RaiseFailFastException", narrow step(failing, via Leavings) Leaves<RaiseFailFast>),
];

fn failing<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Guest<'a> {
    let process = ctx.process();
    let (_, _, env) = ctx.parts();
    Guest::new(env, process)
}
