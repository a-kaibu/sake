//! 使った時間の関数の表。処理は [`sake_kernel32_core::thread::times`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::spent::spent;
use sake_kernel32_core::thread::times::{get_process_times, get_system_time_adjustment, get_system_times, get_thread_times, query_process_cycle_time, query_thread_cycle_time};

/// 時間の関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "GetSystemTimeAdjustment", narrow pure(spent) get_system_time_adjustment),
    api!(Kernel32, "QueryProcessCycleTime", narrow pure(spent) query_process_cycle_time),
    api!(Kernel32, "QueryThreadCycleTime", narrow pure(spent) query_thread_cycle_time),
    api!(Kernel32, "GetProcessTimes", pure(spent) get_process_times),
    api!(Kernel32, "GetSystemTimes", narrow pure(spent) get_system_times),
    api!(Kernel32, "GetThreadTimes", narrow pure(spent) get_thread_times),
];
