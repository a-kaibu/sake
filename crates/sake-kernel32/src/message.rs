//! 文の取り出しと差し込みの関数の表。処理は [`sake_kernel32_core::message::calls`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::formatting::formatting;
use sake_kernel32_core::message::calls;

/// 文の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "FormatMessageA", narrow pure(formatting) calls::format_message_a),
    api!(Kernel32, "FormatMessageW", pure(formatting) calls::format_message_w),
];
