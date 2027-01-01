//! プロセスの名前とコマンド行と起動の情報の関数の表 ([`sake_kernel32_core::process::info`]) と、`ExitProcess` ([`sake_kernel32_core::thread::leaving`])。

use sake::win::api::{Api, api};
use sake::win::kernel32::process_info::process_facts;
use sake_kernel32_core::process::info;
use sake_kernel32_core::thread::leaving::{ExitProcess, Leaves};

use crate::leaving::{Leavings, nothing};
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
    api!(Kernel32, "ExitProcess", step(nothing, via Leavings) Leaves<ExitProcess>),
];
