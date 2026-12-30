//! ディレクトリの名前を読む関数 ([`sake_winfiles::directories`]) の表の行。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
pub use sake::win::kernel32::directories::Out;
use sake::win::kernel32::directories::{
    directories, get_current_directory_a, get_current_directory_w, get_system_directory_a, get_system_directory_w, get_system_wow64_directory_a, get_system_wow64_directory_w, get_temp_path_a, get_temp_path_w, get_windows_directory_a, get_windows_directory_w,
};
use sake::win::step::halted;

/// ディレクトリの名前の関数。
pub static APIS: [Api; 11] = [
    api!(Kernel32, "GetCurrentDirectoryA", pure(directories) get_current_directory_a),
    api!(Kernel32, "GetCurrentDirectoryW", pure(directories) get_current_directory_w),
    api!(Kernel32, "GetWindowsDirectoryA", narrow pure(directories) get_windows_directory_a),
    api!(Kernel32, "GetWindowsDirectoryW", narrow pure(directories) get_windows_directory_w),
    api!(Kernel32, "GetSystemWindowsDirectoryA", narrow pure(directories) get_windows_directory_a),
    api!(Kernel32, "GetSystemWindowsDirectoryW", narrow pure(directories) get_windows_directory_w),
    api!(Kernel32, "GetSystemDirectoryA", narrow pure(directories) get_system_directory_a),
    api!(Kernel32, "GetSystemDirectoryW", narrow pure(directories) get_system_directory_w),
    api!(Kernel32, "GetSystemWow64DirectoryA", narrow pure(directories) get_system_wow64_directory_a),
    api!(Kernel32, "GetSystemWow64DirectoryW", narrow pure(directories) get_system_wow64_directory_w),
    api!(Kernel32, "GetTempPathA", narrow pure(directories) get_temp_path_a),
];

/// GetTempPathW の行。
pub static TEMP_W: [Api; 1] = [api!(Kernel32, "GetTempPathW", pure(directories) get_temp_path_w)];

/// 長さ `length` の名前 (`text` は終わりの 0 まで) を `out` に書く関数 `api` の答え ([`sake_winfiles::directories::write_name`])。
///
/// # 契約
/// - 拒む: [`sake_winfiles::directories::write_name`] の拒むもの
/// - 後: その答え。書けない入れ物は呼び出し元のスレッドの access violation @test(sake::guests curdir::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
pub fn write_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, out: Out, length: usize, text: &[u8]) -> Result<Reply, End> {
    let at = ctx.at();
    match sake::win::kernel32::directories::write_name(directories(ctx).guest(), out, length, text) {
        Ok(answer) => Ok(Reply::Return(answer.value)),
        Err(halt) => halted(api, at, halt),
    }
}
