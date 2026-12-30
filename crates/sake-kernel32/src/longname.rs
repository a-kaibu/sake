//! 名前の長い形と短い形の行 ([`sake_winfiles::longname`])。

use sake::win::api::{Api, api};
use sake::win::kernel32::long_names::{get_long_path_name_a, get_long_path_name_w, get_short_path_name_a, get_short_path_name_w, long_names};

/// 名前の長い形と短い形の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "GetLongPathNameA", narrow pure(long_names) get_long_path_name_a),
    api!(Kernel32, "GetLongPathNameW", pure(long_names) get_long_path_name_w),
    api!(Kernel32, "GetShortPathNameA", narrow pure(long_names) get_short_path_name_a),
    api!(Kernel32, "GetShortPathNameW", narrow pure(long_names) get_short_path_name_w),
];
