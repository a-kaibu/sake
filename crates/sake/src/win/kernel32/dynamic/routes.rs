//! `LoadLibraryExW` で測った名前の道 (guest/loadexw.golden・guest/apisetcom.golden)。

use crate::win::error::WinError;

/// LOAD_LIBRARY_SEARCH_SYSTEM32
pub(super) const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;

/// 読み込んだ後の最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum After {
    /// 変えない。
    Keep,
    /// この値にする。
    Set(WinError),
    /// この旗では測っていない (読み込まずに `Unsupported`)。
    Unmeasured,
}

/// `LoadLibraryExW` で測った名前一つ: 名前 (小文字、".dll" を外す)、読み込む DLL (".dll" を外す)、
/// LOAD_LIBRARY_SEARCH_SYSTEM32 と旗 0 の後の最後のエラー (guest/loadexw.golden)。
#[derive(Clone, Copy, Debug)]
pub(super) struct Route {
    /// 名前。
    pub(super) name: &'static str,
    /// 読み込む DLL。
    pub(super) target: &'static str,
    /// LOAD_LIBRARY_SEARCH_SYSTEM32 の後。
    pub(super) system32: After,
    /// 旗 0 の後。
    pub(super) plain: After,
}

/// 同じ DLL の名前として読み込み、最後のエラーを変えない名前。
///
/// # 契約
/// - 後: 二つの旗のどちらでも最後のエラーを変えない、`name` から `target` への道 @test(sake::guests loadexw::the_default_host_matches_windows)
const fn kept(name: &'static str, target: &'static str) -> Route {
    Route { name, target, system32: After::Keep, plain: After::Keep }
}

/// `LoadLibraryExW` で測った名前 (guest/loadexw.golden)。
pub(super) const ROUTES: [Route; 24] = [
    kept("advapi32", "advapi32"),
    kept("api-ms-win-appmodel-runtime-l1-1-1", "kernel.appcore"),
    kept("api-ms-win-appmodel-runtime-l1-1-2", "kernel.appcore"),
    // 旗 0 だけを測った (guest/apisetcom.golden: combase.dll のハンドルで、最後のエラーは ERROR_FILE_NOT_FOUND)。
    Route { name: "api-ms-win-core-com-l1-1-1", target: "combase", system32: After::Unmeasured, plain: After::Set(WinError::FILE_NOT_FOUND) },
    kept("api-ms-win-core-datetime-l1-1-1", "kernelbase"),
    kept("api-ms-win-core-fibers-l1-1-1", "kernelbase"),
    kept("api-ms-win-core-file-l1-2-2", "kernelbase"),
    kept("api-ms-win-core-file-l2-1-1", "kernelbase"),
    kept("api-ms-win-core-localization-l1-2-1", "kernelbase"),
    kept("api-ms-win-core-localization-obsolete-l1-2-0", "kernelbase"),
    kept("api-ms-win-core-processthreads-l1-1-2", "kernel32"),
    kept("api-ms-win-core-string-l1-1-0", "kernelbase"),
    kept("api-ms-win-core-synch-l1-2-0", "kernelbase"),
    kept("api-ms-win-core-sysinfo-l1-2-1", "kernelbase"),
    Route { name: "api-ms-win-core-winrt-l1-1-0", target: "combase", system32: After::Set(WinError::FILE_NOT_FOUND), plain: After::Set(WinError::FILE_NOT_FOUND) },
    kept("api-ms-win-core-xstate-l2-1-0", "kernelbase"),
    kept("api-ms-win-rtcore-ntuser-window-l1-1-0", "user32"),
    kept("api-ms-win-security-systemfunctions-l1-1-0", "advapi32"),
    kept("ext-ms-win-kernel32-package-current-l1-1-0", "kernel.appcore"),
    kept("ext-ms-win-ntuser-dialogbox-l1-1-0", "user32"),
    kept("ext-ms-win-ntuser-windowstation-l1-1-0", "user32"),
    kept("kernel32", "kernel32"),
    kept("kernelbase", "kernelbase"),
    Route { name: "user32", target: "user32", system32: After::Set(WinError::SXS_KEY_NOT_FOUND), plain: After::Keep },
];

impl Route {
    /// 旗の後の最後のエラー。
    ///
    /// # 契約
    /// - 後: LOAD_LIBRARY_SEARCH_SYSTEM32 なら `system32`、旗 0 なら `plain` @kani(load_ex_routes)
    pub(super) const fn after(&self, system32: bool) -> After {
        if system32 { self.system32 } else { self.plain }
    }
}

/// `LoadLibraryExW` の旗が LOAD_LIBRARY_SEARCH_SYSTEM32 か。
///
/// # 契約
/// - 拒む: 0 と LOAD_LIBRARY_SEARCH_SYSTEM32 の他 (測っていない旗) は None
/// - 後: LOAD_LIBRARY_SEARCH_SYSTEM32 なら真、0 なら偽 @kani(load_ex_routes)
///
/// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u32) -> Option<bool>)]
pub(super) const fn search_system32(flags: u32) -> Option<bool> {
    match flags {
        0 => Some(false),
        LOAD_LIBRARY_SEARCH_SYSTEM32 => Some(true),
        _ => None,
    }
}

/// 測った名前 `stem` の道。
///
/// # 契約
/// - 拒む: 測っていない名前は None
/// - 後: 同じ名前の道 (名前は表で一つずつ) @test(the_measured_routes_are_unique_and_keep_errors)
pub(super) fn route_of(stem: &str) -> Option<&'static Route> {
    ROUTES.iter().find(|route| route.name == stem)
}
