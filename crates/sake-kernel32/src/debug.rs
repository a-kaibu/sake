//! デバッガへの文字列 (`OutputDebugStringA`・`OutputDebugStringW`。[`sake_kernel32_core::exception::debugger`]) の表。

use sake::win::api::{Api, api};
use sake::win::kernel32::seh::raising;
use sake_kernel32_core::exception::debugger::{OutputDebugStringA, OutputDebugStringW};
use sake_kernel32_core::thread::leaving::Leaves;

use crate::leaving::Leavings;

/// デバッガへの文字列の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "OutputDebugStringA", step(raising, via Leavings) Leaves<OutputDebugStringA>),
    api!(Kernel32, "OutputDebugStringW", step(raising, via Leavings) Leaves<OutputDebugStringW>),
];
