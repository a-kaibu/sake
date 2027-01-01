//! プロセスのハンドルを渡すメモリの関数 (kernel32 の VirtualAllocEx・VirtualFreeEx・VirtualProtectEx・VirtualQueryEx・
//! ReadProcessMemory・WriteProcessMemory) と、ページを留める関数 (VirtualLock・VirtualUnlock)。
//!
//! 処理は [`sake_kernel32_core::memory::copy::calls`] にある。

use sake::win::api::{Api, api};
use sake::win::kernel32::othermemory::other_memory;
use sake_kernel32_core::memory::copy::calls;

/// 関数の表。
pub static APIS: [Api; 9] = [
    api!(Kernel32, "VirtualAllocEx", narrow pure(other_memory) calls::virtual_alloc_ex),
    api!(Kernel32, "VirtualFreeEx", narrow pure(other_memory) calls::virtual_free_ex),
    api!(Kernel32, "VirtualProtectEx", narrow pure(other_memory) calls::virtual_protect_ex),
    api!(Kernel32, "VirtualQueryEx", narrow pure(other_memory) calls::virtual_query_ex),
    api!(Kernel32, "ReadProcessMemory", narrow pure(other_memory) calls::read_process_memory),
    api!(Kernel32, "WriteProcessMemory", narrow pure(other_memory) calls::write_process_memory),
    api!(Kernel32, "VirtualLock", narrow pure(other_memory) calls::virtual_lock),
    api!(Kernel32, "VirtualUnlock", narrow pure(other_memory) calls::virtual_unlock),
    api!(Kernel32, "Toolhelp32ReadProcessMemory", narrow pure(other_memory) calls::toolhelp_read_process_memory),
];
