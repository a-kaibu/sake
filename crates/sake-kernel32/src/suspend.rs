//! 他のスレッドを止める・状態を読む (kernel32 の `SuspendThread`・`GetThreadContext`・32 ビットの `RtlCaptureContext`)。`ResumeThread` は [`sake::win::kernel32::priority`]。
//!
//! Windows 実機 (808、guest/suspend.golden) で測った規則:
//! - SuspendThread は前の停止の数を返して一つ増やす。数が 127 なら 0xFFFFFFFF と ERROR_SIGNAL_REFUSED、終わったスレッドは
//!   ERROR_ACCESS_DENIED、NULL とスレッドでないハンドルは ERROR_INVALID_HANDLE。成功は最後のエラーを変えない。
//! - 待っているスレッドを止めると、待ちが解けても再開するまで進まない。
//! - 自分を止めたスレッドは、再開されてから 0 で返る。

use sake::win::api::{Api, api};
use sake::win::kernel32::creating::registers;
use sake::win::kernel32::roster::running;
use sake_kernel32_core::thread::calls::registers::{capture_context, get_thread_context};
use sake_kernel32_core::thread::calls::running::suspend_thread;

/// 他のスレッドを止める関数の表。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "GetThreadContext", narrow pure(registers) get_thread_context),
    api!(Kernel32, "RtlCaptureContext", narrow pure(registers) capture_context),
    api!(Kernel32, "SuspendThread", pure(running) suspend_thread),
];
