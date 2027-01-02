//! プロセスが後のために覚える選びの関数の表 (WOW64 のファイルの置き換え、再起動の登録、終了の順番)。処理は
//! [`sake_kernel32_core::process`] の wow64・restart・shutdown。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::step::Guest;
use sake_kernel32_core::process::restart::{Restarting, register_restart, restart_settings, unregister_restart};
use sake_kernel32_core::process::shutdown::{Ordering, get_shutdown_parameters, set_shutdown_parameters};
use sake_kernel32_core::process::wow64::{Redirecting, disable_redirection, enable_redirection, revert_redirection};

/// 関数の表。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "Wow64DisableWow64FsRedirection", narrow pure(redirecting) disable_redirection),
    api!(Kernel32, "Wow64RevertWow64FsRedirection", narrow pure(redirecting) revert_redirection),
    api!(Kernel32, "Wow64EnableWow64FsRedirection", narrow pure(redirecting) enable_redirection),
    api!(Kernel32, "RegisterApplicationRestart", narrow pure(restarting) register_restart),
    api!(Kernel32, "UnregisterApplicationRestart", narrow pure(restarting) unregister_restart),
    api!(Kernel32, "GetApplicationRestartSettings", narrow pure(restarting) restart_settings),
    api!(Kernel32, "SetProcessShutdownParameters", narrow pure(ordering) set_shutdown_parameters),
    api!(Kernel32, "GetProcessShutdownParameters", narrow pure(ordering) get_shutdown_parameters),
];

fn redirecting<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Redirecting<'a> {
    let process = ctx.process();
    let thread = ctx.thread();
    let (dll, _, env) = ctx.parts();
    Redirecting { thread, off: &mut dll.choices.unredirected, guest: Guest::new(env, process) }
}

fn restarting<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Restarting<'a> {
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    Restarting { registered: &mut dll.choices.restart, guest: Guest::new(env, process) }
}

fn ordering<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Ordering<'a> {
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    Ordering { order: &mut dll.choices.shutdown, guest: Guest::new(env, process) }
}
