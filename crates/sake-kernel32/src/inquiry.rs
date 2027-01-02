//! プロセスと機械を調べる関数の表。処理は [`sake_kernel32_core`] の thread::calls::processes::inquiry・locale::preferred・power。

use sake::win::api::{Api, api};
use sake::win::kernel32::inspected::inspected;
use sake_kernel32_core::locale::preferred::get_thread_ui_language;
use sake_kernel32_core::power::get_system_power_status;
use sake_kernel32_core::thread::calls::processes::inquiry::{check_remote_debugger_present, get_process_id_of_thread, get_process_working_set_size, query_full_process_image_name_a, query_full_process_image_name_w, set_process_working_set_size};

use crate::memory_of as memory;
use crate::region::speaking;

/// 関数の表。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "GetProcessWorkingSetSize", narrow pure(inspected) get_process_working_set_size),
    api!(Kernel32, "SetProcessWorkingSetSize", narrow pure(inspected) set_process_working_set_size),
    api!(Kernel32, "QueryFullProcessImageNameA", narrow pure(inspected) query_full_process_image_name_a),
    api!(Kernel32, "QueryFullProcessImageNameW", narrow pure(inspected) query_full_process_image_name_w),
    api!(Kernel32, "CheckRemoteDebuggerPresent", narrow pure(inspected) check_remote_debugger_present),
    api!(Kernel32, "GetProcessIdOfThread", narrow pure(inspected) get_process_id_of_thread),
    api!(Kernel32, "GetThreadUILanguage", narrow pure(speaking) get_thread_ui_language),
    api!(Kernel32, "GetSystemPowerStatus", narrow pure(memory) get_system_power_status),
];
