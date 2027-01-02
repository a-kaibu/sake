//! 機械の名前の関数の表 ([`sake_kernel32_core::machine`])。

use sake::win::api::{Api, api};
use sake_kernel32_core::machine;

use crate::memory_of as memory;

/// 機械の名前の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "GetComputerNameA", narrow pure(memory) machine::get_computer_name_a),
    api!(Kernel32, "GetComputerNameW", narrow pure(memory) machine::get_computer_name_w),
    api!(Kernel32, "GetComputerNameExA", narrow pure(memory) machine::get_computer_name_ex_a),
    api!(Kernel32, "GetComputerNameExW", pure(memory) machine::get_computer_name_ex_w),
];
