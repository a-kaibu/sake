//! ファイルの検索の関数の表。処理は [`sake_winfiles::searching`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::searching::searching;
use sake_winfiles::searching as find;

/// ファイルの検索の関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "FindFirstFileA", pure(searching) find::find_first_file_a),
    api!(Kernel32, "FindFirstFileW", pure(searching) find::find_first_file_w),
    api!(Kernel32, "FindFirstFileExA", narrow pure(searching) find::find_first_file_ex_a),
    api!(Kernel32, "FindFirstFileExW", pure(searching) find::find_first_file_ex_w),
    api!(Kernel32, "FindNextFileA", pure(searching) find::find_next_file_a),
    api!(Kernel32, "FindNextFileW", pure(searching) find::find_next_file_w),
    api!(Kernel32, "FindClose", pure(searching) find::find_close),
];
