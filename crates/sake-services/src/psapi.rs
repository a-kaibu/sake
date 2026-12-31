//! psapi の関数の表。処理は kernel32 と同じ ([`sake_kernel32_core`])。

use sake::win::api::{Api, api};
use sake::win::kernel32::memcounters::{counting, modules};
use sake_kernel32_core::memory::counters::calls::get_process_memory_info;
use sake_kernel32_core::modules::calls::enum_process_modules;
use sake_save::Save;

/// psapi の状態 (プロセスごと。`sake_windows::leaves` が持つ)。読み込んだ DLL は kernel32 とプロセスの核が持つので、自分の状態を持たない。
#[derive(Debug, Default, Save)]
pub struct Psapi;

sake::win::leaf::leaf!(Psapi, Psapi);

impl sake::win::ctx::SetsLastError for Psapi {}

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// メモリの量とモジュールの一覧の関数。
static APIS: [Api; 2] = [
    api!(Psapi, "GetProcessMemoryInfo", pure(counting::<Psapi>) get_process_memory_info),
    api!(Psapi, "EnumProcessModules", pure(modules::<Psapi>) enum_process_modules),
];
