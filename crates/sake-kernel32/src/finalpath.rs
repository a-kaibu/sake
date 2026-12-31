//! 開いたものの名前の関数の表。処理は [`sake_winfiles::finalpath`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::final_paths::final_paths;
use sake_winfiles::finalpath;

/// 開いたものの名前の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetFinalPathNameByHandleA", narrow pure(final_paths) finalpath::get_final_path_name_by_handle_a),
    api!(Kernel32, "GetFinalPathNameByHandleW", pure(final_paths) finalpath::get_final_path_name_by_handle_w),
];
