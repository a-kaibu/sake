//! 文字の種類と大文字小文字の写しの行 ([`sake_kernel32_core::ctype::calls`])。

use sake::win::api::{Api, api};
use sake::win::kernel32::typing::{get_string_type_a, get_string_type_ex_w, get_string_type_w, lc_map_string_ex, lc_map_string_w, typing};

/// 文字の種類と写しの関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "GetStringTypeA", narrow pure(typing) get_string_type_a),
    api!(Kernel32, "GetStringTypeExA", pure(typing) get_string_type_a),
    api!(Kernel32, "GetStringTypeExW", pure(typing) get_string_type_ex_w),
    api!(Kernel32, "GetStringTypeW", pure(typing) get_string_type_w),
    api!(Kernel32, "LCMapStringEx", pure(typing) lc_map_string_ex),
    api!(Kernel32, "LCMapStringW", pure(typing) lc_map_string_w),
];
