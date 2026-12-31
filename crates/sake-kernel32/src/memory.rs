//! 仮想メモリ (kernel32 の VirtualAlloc・VirtualFree・VirtualQuery・VirtualProtect) と命令のキャッシュ (FlushInstructionCache)。
//! 関数の処理は [`sake_kernel32_core::memory::space::entry`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::spaces::spaces;
use sake_kernel32_core::memory::space::entry::{flush_instruction_cache, virtual_alloc, virtual_free, virtual_protect, virtual_query};

/// 関数の表。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "VirtualAlloc", pure(spaces) virtual_alloc),
    api!(Kernel32, "VirtualFree", pure(spaces) virtual_free),
    api!(Kernel32, "VirtualQuery", narrow pure(spaces) virtual_query),
    api!(Kernel32, "VirtualProtect", pure(spaces) virtual_protect),
    api!(Kernel32, "FlushInstructionCache", narrow pure(spaces) flush_instruction_cache),
];
