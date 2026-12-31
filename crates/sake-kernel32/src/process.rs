//! プロセスの名前とコマンド行と起動の情報の関数の表 ([`sake_kernel32_core::process::info`]) と、`ExitProcess`。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::ExitNumber;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::process_info::process_facts;
use sake::win::kernel32::needs;
use sake::win::leaf::Requests;
use sake_kernel32_core::process::info;

use crate::memory_of as memory;

/// プロセスの名前とコマンド行の関数。
pub static APIS: [Api; 9] = [
    api!(Kernel32, "GetCommandLineA", pure(process_facts) info::get_command_line_a),
    api!(Kernel32, "GetCommandLineW", pure(process_facts) info::get_command_line_w),
    api!(Kernel32, "GetModuleFileNameA", pure(process_facts) info::get_module_file_name_a),
    api!(Kernel32, "GetModuleFileNameW", pure(process_facts) info::get_module_file_name_w),
    api!(Kernel32, "GetStartupInfoA", pure(process_facts) info::get_startup_info_a),
    api!(Kernel32, "GetStartupInfoW", pure(process_facts) info::get_startup_info_w),
    api!(Kernel32, "SetHandleCount", narrow pure(memory) info::set_handle_count),
    api!(Kernel32, "GetCurrentProcess", pure(memory) info::get_current_process),
    api!(Kernel32, "ExitProcess", portable exit_process),
];

/// `ExitProcess(終了コード)`。
fn exit_process(ctx: &mut Ctx<'_, '_, Kernel32>, requests: Requests<'_, '_>, (code,): (ExitNumber,)) -> Result<Reply, End> {
    needs::exit_process(ctx, requests, code.0)
}
