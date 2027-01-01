//! スレッドを終えること (kernel32 の `ExitThread`。[`sake_kernel32_core::thread::leaving`])。
//!
//! Windows と同じく、知らせる関数 (DLL の初期化の関数と TLS の関数) を DLL_THREAD_DETACH で呼んでから
//! スレッドを終える。プロセスの最後のスレッドなら、ExitProcess と同じくプロセスを終える
//! (guest/threadexit.golden)。

use sake::win::api::{Api, api};
use sake_kernel32_core::thread::leaving::{ExitThread, Leaves};

use crate::leaving::{Leavings, nothing};

/// スレッドを終える関数。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "ExitThread", step(nothing, via Leavings) Leaves<ExitThread>),
];
