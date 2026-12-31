//! 優先度の種類の関数の表。処理は [`sake_kernel32_core::thread::settings::calls::class`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::owners::owners;
use sake_kernel32_core::thread::settings::calls::class::{get_priority_class, set_priority_class};

/// 優先度の種類の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetPriorityClass", narrow pure(owners) get_priority_class),
    api!(Kernel32, "SetPriorityClass", narrow pure(owners) set_priority_class),
];
