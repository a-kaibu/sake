//! スレッドの説明 (kernel32 の `SetThreadDescription`・`GetThreadDescription`) の表。処理は
//! [`sake_kernel32_core::thread::calls::describing`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::creating::describing;
use sake_kernel32_core::thread::calls::describing::{get_thread_description, set_thread_description};

/// スレッドの説明の関数。
pub static APIS: [Api; 2] = [api!(Kernel32, "SetThreadDescription", pure(describing) set_thread_description), api!(Kernel32, "GetThreadDescription", pure(describing) get_thread_description)];
