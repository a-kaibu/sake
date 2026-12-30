//! `MulDiv` の行 ([`sake_kernel32_core::muldiv`])。

use sake::win::api::{Api, api};
use sake_kernel32_core::muldiv::mul_div_api;

use crate::memory_of as memory;

/// 掛けて割る関数。
pub static APIS: [Api; 1] = [api!(Kernel32, "MulDiv", pure(memory) mul_div_api)];
