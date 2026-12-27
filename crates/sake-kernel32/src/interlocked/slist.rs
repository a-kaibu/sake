//! 一方向の不可分のリストの関数の表。処理は [`sake_kernel32_core::interlocked::slist`]。

use sake::win::api::{Api, Widths, api};
use sake_kernel32_core::interlocked::slist::{interlocked_flush_slist, interlocked_pop_entry_slist, interlocked_push_entry_slist, query_depth_slist};

use crate::memory_of as memory;

/// リストの関数。32 ビットだけの行は、x64 のゲストで実機の記録を取っていない。
pub static APIS: [Api; 4] = [
    Api { widths: Widths::Narrow, ..api!(Kernel32, "InterlockedPushEntrySList", pure(memory) interlocked_push_entry_slist) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "InterlockedPopEntrySList", pure(memory) interlocked_pop_entry_slist) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "InterlockedFlushSList", pure(memory) interlocked_flush_slist) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "QueryDepthSList", pure(memory) query_depth_slist) },
];
