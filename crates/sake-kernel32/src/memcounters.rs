//! プロセスのメモリの量 (kernel32 の `K32GetProcessMemoryInfo`)。処理は psapi の `GetProcessMemoryInfo` と同じ。

use sake::win::api::{Api, api};
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::memcounters::counting;
use sake_kernel32_core::memory::counters::calls::get_process_memory_info;

/// メモリの量の関数。
pub static APIS: [Api; 1] = [api!(Kernel32, "K32GetProcessMemoryInfo", narrow pure(counting::<Kernel32>) get_process_memory_info)];
