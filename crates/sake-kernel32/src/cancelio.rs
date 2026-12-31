//! 待っている入出力の取り消し (kernel32 の `CancelIo`・`CancelIoEx`)。関数の処理は [`sake_kernel32_core::pipe::cancel`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::cancelling::cancelling;
use sake_kernel32_core::pipe::cancel::{cancel_io, cancel_io_ex};

/// 入出力を取り消す関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CancelIo", pure(cancelling) cancel_io),
    api!(Kernel32, "CancelIoEx", narrow pure(cancelling) cancel_io_ex),
];
