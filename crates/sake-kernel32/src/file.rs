//! 標準のハンドルとファイルの読み書き (kernel32 の GetStdHandle・ReadFile・WriteFile・SetEndOfFile)。
//!
//! SetEndOfFile の規則は [`sake_winfiles::truncating`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::seeking::truncating;
use sake::win::kernel32::standard_handles::standard_handles;
use sake_kernel32_core::handles::standard::{get_std_handle, set_std_handle};
use sake_winfiles::readwrite::{ReadFile, WriteFile};
use sake_winfiles::truncating::SetEndOfFile;

use crate::moving::Mover;

/// 関数の表。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "GetStdHandle", pure(standard_handles) get_std_handle),
    api!(Kernel32, "SetStdHandle", pure(standard_handles) set_std_handle),
    api!(Kernel32, "ReadFile", step(truncating, via Mover) ReadFile),
    api!(Kernel32, "WriteFile", step(truncating, via Mover) WriteFile),
    api!(Kernel32, "SetEndOfFile", step(truncating) SetEndOfFile),
];
