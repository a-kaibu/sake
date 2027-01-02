//! プロセスとモジュールの一覧の写し (kernel32 の `CreateToolhelp32Snapshot`・`Process32First`・`Module32First` など) の表。処理は
//! [`sake_kernel32_core::process::toolhelp`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::walking::{taking, walking};
use sake_kernel32_core::process::toolhelp::calls;
use sake_kernel32_core::process::toolhelp::taking::create_snapshot;

/// 一覧の関数。
pub static APIS: [Api; 9] = [
    api!(Kernel32, "CreateToolhelp32Snapshot", pure(taking) create_snapshot),
    api!(Kernel32, "Process32First", narrow pure(walking) calls::process32_first),
    api!(Kernel32, "Process32Next", narrow pure(walking) calls::process32_next),
    api!(Kernel32, "Process32FirstW", narrow pure(walking) calls::process32_first_wide),
    api!(Kernel32, "Process32NextW", narrow pure(walking) calls::process32_next_wide),
    api!(Kernel32, "Module32First", narrow pure(walking) calls::module32_first),
    api!(Kernel32, "Module32Next", narrow pure(walking) calls::module32_next),
    api!(Kernel32, "Module32FirstW", narrow pure(walking) calls::module32_first_wide),
    api!(Kernel32, "Module32NextW", narrow pure(walking) calls::module32_next_wide),
];
