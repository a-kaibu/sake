//! OS の版の関数の表 ([`sake_kernel32_core::version`])。

use sake::win::api::{Api, api};
use sake_kernel32_core::version::calls::get_product_info;
use sake_kernel32_core::version::info;

use crate::memory_of as memory;

/// OS の版の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "GetProductInfo", pure(memory) get_product_info),
    api!(Kernel32, "GetVersionExA", narrow pure(memory) info::get_version_ex_a),
    api!(Kernel32, "GetVersionExW", pure(memory) info::get_version_ex_w),
    api!(Kernel32, "GetVersion", pure(memory) info::get_version),
];
