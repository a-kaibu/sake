//! ファイルの情報の関数の表と、名前で尋ねる `GetFileAttributesEx`。
//!
//! 開いたハンドルの情報と時刻は [`sake_winfiles::info`] にある。属性は GetFileAttributes と同じ
//! ([`crate::win::kernel32::folders`])。成功は最後のエラーを変えず、失敗は何も書かない (guest/attrex.golden)。

use sake::win::api::{Api, api};
use sake::win::kernel32::informing::informing;
use sake::win::kernel32::looking::stating_view;
use sake_winfiles::info::{get_file_information_by_handle, get_file_information_by_handle_ex, get_file_time, set_file_time};
use sake_winfiles::looking::stating;

/// ファイルの情報の関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "GetFileAttributesExA", narrow pure(stating_view) stating::get_file_attributes_ex_a),
    api!(Kernel32, "GetFileAttributesExW", pure(stating_view) stating::get_file_attributes_ex_w),
    api!(Kernel32, "GetFileInformationByHandle", pure(informing) get_file_information_by_handle),
    api!(Kernel32, "GetFileInformationByHandleEx", pure(informing) get_file_information_by_handle_ex),
    api!(Kernel32, "GetFileTime", narrow pure(informing) get_file_time),
    api!(Kernel32, "SetFileTime", pure(informing) set_file_time),
];

