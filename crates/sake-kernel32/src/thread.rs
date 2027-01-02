//! スレッドを作る関数 (kernel32 の `CreateThread`・`CreateRemoteThread`・`CreateRemoteThreadEx`) の表。処理は
//! [`sake_kernel32_core::thread::calls::creating`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::creating::creating;
use sake_kernel32_core::thread::calls::creating::{create_remote_thread, create_remote_thread_ex, create_thread};

/// 関数の表。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "CreateRemoteThread", narrow pure(creating) create_remote_thread),
    api!(Kernel32, "CreateRemoteThreadEx", narrow pure(creating) create_remote_thread_ex),
    api!(Kernel32, "CreateThread", pure(creating) create_thread),
];
