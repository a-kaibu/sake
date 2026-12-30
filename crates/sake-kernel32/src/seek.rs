//! ファイルの位置と長さの関数の表。処理は [`sake_winfiles::seek`] にある。

use sake::win::api::{Api, api};
use sake::win::kernel32::seeking::seeking;
use sake_winfiles::seek::{get_file_size, get_file_size_ex, get_file_type, set_file_pointer, set_file_pointer_ex};

/// ファイルの位置と長さの関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "SetFilePointer", pure(seeking) set_file_pointer),
    api!(Kernel32, "SetFilePointerEx", pure(seeking) set_file_pointer_ex),
    api!(Kernel32, "GetFileSize", pure(seeking) get_file_size),
    api!(Kernel32, "GetFileSizeEx", pure(seeking) get_file_size_ex),
    api!(Kernel32, "GetFileType", pure(seeking) get_file_type),
];
