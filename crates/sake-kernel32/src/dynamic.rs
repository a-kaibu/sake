//! 実行中のモジュールの読み込み・解放・引き当て (kernel32 の `LoadLibrary`・`FreeLibrary`・`GetModuleHandle`・`GetProcAddress` など)。
//!
//! 決まりは [`sake_winload`] にあり、ここは関数の並びと、プロセスに頼むことの運び方だけを持つ。

mod loads;

use sake::win::api::{Api, api};
use sake_winload::finding::ex::GetModuleHandleExW;
use sake_winload::finding::procs::GetProcAddress;
use sake_winload::finding::{disable_thread_library_calls, get_module_handle_a, get_module_handle_w, set_default_dll_directories};
use sake_winload::loading::calls::{FreeLibrary, FreeLibraryAndExitThread, LoadLibraryA, LoadLibraryExA, LoadLibraryExW, LoadLibraryW, Loads};

use crate::dynamic::loads::{Errands, loads};

/// 実行中のモジュールの関数。
pub static APIS: [Api; 12] = [
    api!(Kernel32, "SetDefaultDllDirectories", pure(loads) set_default_dll_directories),
    api!(Kernel32, "DisableThreadLibraryCalls", narrow pure(loads) disable_thread_library_calls),
    api!(Kernel32, "LoadLibraryA", step(loads, via Errands) Loads<LoadLibraryA>),
    api!(Kernel32, "LoadLibraryW", step(loads, via Errands) Loads<LoadLibraryW>),
    api!(Kernel32, "LoadLibraryExA", step(loads, via Errands) Loads<LoadLibraryExA>),
    api!(Kernel32, "LoadLibraryExW", step(loads, via Errands) Loads<LoadLibraryExW>),
    api!(Kernel32, "FreeLibrary", step(loads, via Errands) Loads<FreeLibrary>),
    api!(Kernel32, "FreeLibraryAndExitThread", step(loads, via Errands) Loads<FreeLibraryAndExitThread>),
    api!(Kernel32, "GetModuleHandleA", pure(loads) get_module_handle_a),
    api!(Kernel32, "GetModuleHandleW", pure(loads) get_module_handle_w),
    api!(Kernel32, "GetModuleHandleExW", step(loads, via Errands) Loads<GetModuleHandleExW>),
    api!(Kernel32, "GetProcAddress", step(loads, via Errands) Loads<GetProcAddress>),
];
