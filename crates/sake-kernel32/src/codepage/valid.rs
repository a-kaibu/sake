//! コードページと地域が使えるかの行 ([`sake_kernel32_core::codepage::valid`])。

use sake::win::api::{Api, api};
use sake_kernel32_core::codepage::valid::{is_valid_code_page, is_valid_locale};
pub use sake_kernel32_core::codepage::valid::measured_locale_validity;

use crate::memory_of as memory;

/// コードページが使えるかの関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "IsValidCodePage", pure(memory) is_valid_code_page),
    api!(Kernel32, "IsValidLocale", pure(memory) is_valid_locale),
];
