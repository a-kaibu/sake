//! プロセスの端末のセッション (kernel32 の `ProcessIdToSessionId`・`WTSGetActiveConsoleSessionId`)。
//!
//! 答えは Windows 実機 (guest/wtsquery.golden) で測った。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::args::ProcessNumber;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::{Kernel32, needs};
use sake_kernel32_core::sessions::{CONSOLE, Processes};

/// 端末のセッションの関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "ProcessIdToSessionId", portable process_id_to_session_id),
    api!(Kernel32, "WTSGetActiveConsoleSessionId", portable wts_get_active_console_session_id),
];

/// `ProcessIdToSessionId(番号, 出力先)`。
///
/// # 契約
/// - 後: 在るプロセスの番号ならそのセッションを書いて TRUE (最後のエラーは変えない)。NULL の出力先と無い番号は FALSE と ERROR_INVALID_PARAMETER @test(sake::guests wtsquery::the_default_host_matches_windows)
/// - 変える: ctx
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (ProcessNumber, Va)) -> Result<Reply, End>)]
fn process_id_to_session_id(ctx: &mut Ctx<'_, '_, Kernel32>, (id, out): (ProcessNumber, Va)) -> Result<Reply, End> {
    let running: Vec<u32> = needs::running_processes(ctx).iter().map(|member| member.pid).collect();
    let Some(session) = Processes(&running).session_of(id.0).filter(|_| out.get() != 0) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    Ok(Reply::after(ctx.write_or_raise(out, &session.to_le_bytes())?, Reply::Return(TRUE)))
}

/// `WTSGetActiveConsoleSessionId()`。
///
/// # 契約
/// - 後: コンソールのセッションの番号 @test(sake::guests wtsquery::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
const fn wts_get_active_console_session_id(_: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(CONSOLE))
}
