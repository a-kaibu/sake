//! プロセスとスレッドの CPU の割り当て (kernel32 の `OpenProcess`・`GetProcessAffinityMask`・`SetProcessAffinityMask`・
//! `SetThreadAffinityMask`・`SetThreadIdealProcessor`)。
//!
//! 吉里吉里2 は起動の初めに自分のプロセスを PROCESS_QUERY_INFORMATION で開いて割り当てを問い、止めて作った
//! スレッドを最初の CPU に固めてから動かす。sake が見せる CPU は、Windows 実機 (CI の windows-2025) と同じ 4 つ
//! (guest/affinity.golden の `ask.pseudo`)。スレッドの進め方は割り当てで変わらないので、マスクと望みの CPU
//! は覚えて返すだけ ([`sake_kernel32_core::thread::calls`])。
//! 開けるプロセスは自分だけ。

use sake::win::api::{Api, api};
use sake::win::kernel32::affinity_of::processes;
use sake::win::kernel32::roster::{grouped, roster};
use sake_kernel32_core::thread::calls::grouped::get_thread_group_affinity;
use sake_kernel32_core::thread::calls::open_process;
use sake_kernel32_core::thread::calls::placing::{set_thread_affinity_mask, set_thread_ideal_processor};
use sake_kernel32_core::thread::calls::processes::jobs::is_process_in_job;
use sake_kernel32_core::thread::calls::processes::{get_process_affinity_mask, set_process_affinity_mask};

/// CPU の割り当ての関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "OpenProcess", pure(roster) open_process),
    api!(Kernel32, "GetProcessAffinityMask", pure(processes) get_process_affinity_mask),
    api!(Kernel32, "SetProcessAffinityMask", pure(processes) set_process_affinity_mask),
    api!(Kernel32, "SetThreadAffinityMask", pure(roster) set_thread_affinity_mask),
    api!(Kernel32, "SetThreadIdealProcessor", narrow pure(roster) set_thread_ideal_processor),
    api!(Kernel32, "GetThreadGroupAffinity", narrow pure(grouped) get_thread_group_affinity),
    api!(Kernel32, "IsProcessInJob", narrow pure(processes) is_process_in_job),
];

pub use sake_kernel32_core::thread::calls::ALL_ACCESS;
