//! 名前を所の並びから探す関数の表 ([`sake_winfiles::searchpath`])。

use sake::win::api::{Api, api};
use sake::win::kernel32::search_paths::{self, search_paths};

pub static APIS: [Api; 4] = [
    api!(Kernel32, "NeedCurrentDirectoryForExePathA", narrow pure(search_paths) search_paths::need_current_directory_for_exe_path_a),
    api!(Kernel32, "NeedCurrentDirectoryForExePathW", narrow pure(search_paths) search_paths::need_current_directory_for_exe_path_w),
    api!(Kernel32, "SearchPathA", pure(search_paths) search_paths::search_path_a),
    api!(Kernel32, "SearchPathW", pure(search_paths) search_paths::search_path_w),
];
