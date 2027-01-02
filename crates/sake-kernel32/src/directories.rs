//! ディレクトリの名前を読む関数 ([`sake_winfiles::directories`]) の表の行。

use sake::win::api::{Api, api};
use sake::win::kernel32::directories::{
    directories, get_current_directory_a, get_current_directory_w, get_system_directory_a, get_system_directory_w, get_system_wow64_directory_a, get_system_wow64_directory_w, get_temp_path_a, get_temp_path_w, get_temp_path2_a, get_temp_path2_w, get_windows_directory_a, get_windows_directory_w,
};

/// ディレクトリの名前の関数。
pub static APIS: [Api; 13] = [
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
    api!(Kernel32, "GetTempPath2A", narrow pure(directories) get_temp_path2_a),
    api!(Kernel32, "GetTempPath2W", narrow pure(directories) get_temp_path2_w),
];

/// GetTempPathW の行。
pub static TEMP_W: [Api; 1] = [api!(Kernel32, "GetTempPathW", pure(directories) get_temp_path_w)];

