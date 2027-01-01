//! ハンドルを写す関数と、ハンドルの印 (kernel32 の `DuplicateHandle`・`GetHandleInformation`・`SetHandleInformation`) の表の行。
//!
//! DuplicateHandle の規則は [`sake_winfiles::duplicating`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::duplicating::duplicating;
use sake::win::kernel32::handle_facts::handle_flags;
use sake_kernel32_core::handles::information;
use sake_winfiles::duplicating::duplicate_handle;

/// ハンドルを写す関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "DuplicateHandle", pure(duplicating) duplicate_handle),
    api!(Kernel32, "GetHandleInformation", narrow pure(handle_flags) information::get_handle_information),
    api!(Kernel32, "SetHandleInformation", narrow pure(handle_flags) information::set_handle_information),
];
