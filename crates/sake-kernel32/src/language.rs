//! 言語の名前 (kernel32 の `VerLanguageNameA`・`W`)。処理は [`sake_kernel32_core::language::calls`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::language_names::language_names;
use sake_kernel32_core::language::calls::{ver_language_name_a, ver_language_name_w};

/// kernel32 の言語の名前の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "VerLanguageNameA", narrow pure(language_names::<sake::win::kernel32::Kernel32>) ver_language_name_a),
    api!(Kernel32, "VerLanguageNameW", narrow pure(language_names::<sake::win::kernel32::Kernel32>) ver_language_name_w),
];
