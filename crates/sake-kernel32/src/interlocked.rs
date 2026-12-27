//! 不可分の操作の関数の表。処理は [`sake_kernel32_core::interlocked`]。

use sake::win::api::{Api, Widths, api};
use sake_kernel32_core::interlocked::{
    initialize_slist_head, interlocked_compare_exchange, interlocked_decrement, interlocked_exchange, interlocked_exchange_add,
    interlocked_increment,
};

use crate::memory_of as memory;

pub(crate) mod slist;

/// 不可分の操作の関数。32 ビットだけの行は、x64 のゲストで実機の記録を取っていない。
pub static APIS: [Api; 6] = [
    Api { widths: Widths::Narrow, ..api!(Kernel32, "InitializeSListHead", pure(memory) initialize_slist_head) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "InterlockedIncrement", pure(memory) interlocked_increment) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "InterlockedDecrement", pure(memory) interlocked_decrement) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "InterlockedExchange", pure(memory) interlocked_exchange) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "InterlockedExchangeAdd", pure(memory) interlocked_exchange_add) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "InterlockedCompareExchange", pure(memory) interlocked_compare_exchange) },
];
