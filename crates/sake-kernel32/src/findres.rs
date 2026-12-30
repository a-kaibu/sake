//! 資源を引いて読む関数の表。処理は [`sake_kernel32_core::resources::calls`] にある。

use sake::end::End;
use sake::pe::Key;
use sake::win::Core;
use sake::win::api::{Api, api};
use sake::win::error::WinError;
use sake::win::kernel32::images::modules;
pub use sake::win::kernel32::images::Found;
use sake::win::kernel32::vm::ended;
use sake_kernel32_core::resources::Wanted;
use sake_kernel32_core::resources::calls::{find_resource_a, find_resource_ex_a, find_resource_ex_w, find_resource_w, free_resource, load_resource, lock_resource, lookup, sizeof_resource};

/// 資源を引いて読む関数。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "FindResourceA", pure(modules) find_resource_a),
    api!(Kernel32, "FindResourceW", pure(modules) find_resource_w),
    api!(Kernel32, "FindResourceExA", narrow pure(modules) find_resource_ex_a),
    api!(Kernel32, "FindResourceExW", narrow pure(modules) find_resource_ex_w),
    api!(Kernel32, "LoadResource", pure(modules) load_resource),
    api!(Kernel32, "LockResource", pure(modules) lock_resource),
    api!(Kernel32, "SizeofResource", pure(modules) sizeof_resource),
    api!(Kernel32, "FreeResource", narrow pure(modules) free_resource),
];

/// 言語を指定しない検索 (FindResource)。
///
/// # 契約
/// - 拒む: [`lookup`] と同じ
/// - 後: [`lookup`] の言語 0 の答え @test(sake::guests d3dxtexres::the_default_host_matches_windows)
///
/// # Errors
/// 知らないモジュールと測っていない言語の組み合わせは扱わない使い方。
pub fn lookup_neutral(core: &Core, api: &'static str, module: u32, keys: (&Key, &Key)) -> Result<Result<Found, WinError>, End> {
    lookup(core, module, keys, Wanted(0)).map_err(|halt| ended(api, halt))
}
