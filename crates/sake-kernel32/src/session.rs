//! 端末のセッションの関数の表 ([`sake_kernel32_core::sessions::calls`])。

use sake::win::api::{Api, api};
use sake::win::kernel32::handle_facts::running;
use sake_kernel32_core::sessions::calls;

use crate::memory_of as memory;

/// 端末のセッションの関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "ProcessIdToSessionId", pure(running) calls::process_id_to_session_id),
    api!(Kernel32, "WTSGetActiveConsoleSessionId", pure(memory) calls::wts_get_active_console_session_id),
];
