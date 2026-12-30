//! 名前の属性を変える (kernel32 の `SetFileAttributesA`・`SetFileAttributesW`)。処理は [`sake_winfiles::marking`] にある。

use sake::win::api::{Api, api};
use sake::win::kernel32::marks::marking;
use sake_winfiles::marking::{set_file_attributes_a, set_file_attributes_w};

/// 属性を変える関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "SetFileAttributesA", pure(marking) set_file_attributes_a),
    api!(Kernel32, "SetFileAttributesW", pure(marking) set_file_attributes_w),
];
