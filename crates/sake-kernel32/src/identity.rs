//! プロセスとスレッドの番号の関数の表。処理は [`sake_kernel32_core::thread::calls`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::roster::roster;
use sake_kernel32_core::thread::calls::{get_process_id, get_thread_id, open_thread};

/// 番号の関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "GetProcessId", narrow pure(roster) get_process_id),
    api!(Kernel32, "GetThreadId", narrow pure(roster) get_thread_id),
    api!(Kernel32, "OpenThread", narrow pure(roster) open_thread),
];
