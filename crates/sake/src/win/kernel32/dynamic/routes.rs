//! `LoadLibraryExW` で測った名前の道 (guest/loadexw.golden・guest/apisetcom.golden・guest/winrtinit.golden)。

use crate::win::error::WinError;

/// LOAD_LIBRARY_SEARCH_SYSTEM32
pub(super) const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;

/// 行き先の DLL が Windows で初めて読み込まれたときの最後のエラー。読み込んであった DLL の名前を読んでも最後のエラーは変わらない
/// (guest/loadexw.golden の user32 の旗 0、guest/winrtinit.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum First {
    /// 変えない。
    Keep,
    /// この値にする。
    Set(WinError),
}

/// DLL `target` (".dll" を外した小文字) が初めて読み込まれたときの最後のエラー。
///
/// # 契約
/// - 後: combase は ERROR_FILE_NOT_FOUND、user32 は ERROR_SXS_KEY_NOT_FOUND、uxtheme は 0、comctl32 は ERROR_MOD_NOT_FOUND、他は変えない @test(sake::guests loadexw::the_default_host_matches_windows) @test(sake::guests apisetcom::the_default_host_matches_windows) @kani(load_ex_routes)
pub(super) const fn first_load(target: &str) -> First {
    match target.as_bytes() {
        b"combase" => First::Set(WinError::FILE_NOT_FOUND),
        b"comctl32" => First::Set(WinError::MOD_NOT_FOUND),
        b"user32" => First::Set(WinError::SXS_KEY_NOT_FOUND),
        b"uxtheme" => First::Set(WinError::SUCCESS),
        _ => First::Keep,
    }
}

/// `LoadLibraryExW` で測った名前一つ: 名前 (小文字、".dll" を外す) と、読み込む DLL (".dll" を外す)。
#[derive(Clone, Copy, Debug)]
pub(super) struct Route {
    /// 名前。
    pub(super) name: &'static str,
    /// 読み込む DLL。
    pub(super) target: &'static str,
}

/// 名前 `name` から DLL `target` への道。
///
/// # 契約
/// - 後: その名前と行き先の道 @test(sake::guests loadexw::the_default_host_matches_windows)
const fn route(name: &'static str, target: &'static str) -> Route {
    Route { name, target }
}

/// `LoadLibraryExW` で測った名前 (guest/loadexw.golden・guest/apisetcom.golden・guest/winrtinit.golden・guest/x64proc.golden)。
pub(super) const ROUTES: [Route; 31] = [
    route("advapi32", "advapi32"),
    route("api-ms-win-appmodel-runtime-l1-1-1", "kernel.appcore"),
    route("api-ms-win-appmodel-runtime-l1-1-2", "kernel.appcore"),
    route("api-ms-win-core-com-l1-1-1", "combase"),
    route("api-ms-win-core-datetime-l1-1-1", "kernelbase"),
    route("api-ms-win-core-fibers-l1-1-0", "kernelbase"),
    route("api-ms-win-core-fibers-l1-1-1", "kernelbase"),
    route("api-ms-win-core-fibers-l1-1-2", "kernelbase"),
    route("api-ms-win-core-file-l1-2-2", "kernelbase"),
    route("api-ms-win-core-file-l1-2-4", "kernelbase"),
    route("api-ms-win-core-file-l2-1-1", "kernelbase"),
    route("api-ms-win-core-file-l2-1-4", "kernelbase"),
    route("api-ms-win-core-localization-l1-2-1", "kernelbase"),
    route("api-ms-win-core-localization-obsolete-l1-2-0", "kernelbase"),
    route("api-ms-win-core-processthreads-l1-1-2", "kernel32"),
    route("api-ms-win-core-string-l1-1-0", "kernelbase"),
    route("api-ms-win-core-synch-l1-2-0", "kernelbase"),
    route("api-ms-win-core-sysinfo-l1-2-1", "kernelbase"),
    route("api-ms-win-core-winrt-l1-1-0", "combase"),
    route("api-ms-win-core-winrt-string-l1-1-0", "combase"),
    route("api-ms-win-core-xstate-l2-1-0", "kernelbase"),
    route("api-ms-win-rtcore-ntuser-window-l1-1-0", "user32"),
    route("api-ms-win-security-systemfunctions-l1-1-0", "advapi32"),
    route("comctl32", "comctl32"),
    route("ext-ms-win-kernel32-package-current-l1-1-0", "kernel.appcore"),
    route("ext-ms-win-ntuser-dialogbox-l1-1-0", "user32"),
    route("ext-ms-win-ntuser-windowstation-l1-1-0", "user32"),
    route("kernel32", "kernel32"),
    route("kernelbase", "kernelbase"),
    route("user32", "user32"),
    route("uxtheme", "uxtheme"),
];

/// `LoadLibraryExW` の旗 `flags` を測ったか (0 と LOAD_LIBRARY_SEARCH_SYSTEM32。どちらも測った名前の答えは同じ)。
///
/// # 契約
/// - 後: 0 か LOAD_LIBRARY_SEARCH_SYSTEM32 なら真、他は偽 @kani(load_ex_routes)
///
/// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
pub(super) const fn measured_flags(flags: u32) -> bool {
    matches!(flags, 0 | LOAD_LIBRARY_SEARCH_SYSTEM32)
}

/// 測った名前 `stem` の道。
///
/// # 契約
/// - 拒む: 測っていない名前は None
/// - 後: 同じ名前の道 (名前は表で一つずつ) @test(the_measured_routes_are_unique_and_keep_errors)
pub(super) fn route_of(stem: &str) -> Option<&'static Route> {
    ROUTES.iter().find(|route| route.name == stem)
}

/// import 表の名前 `module` が API の集まりの名前なら、その行き先の DLL (".dll" を外す)。Windows の読み込みは、API の集まりの
/// 名前をファイルより先に行き先へ読み替える (guest/apisetimport.golden)。
///
/// # 契約
/// - 後: `api-ms-`・`ext-ms-` の名前で道のあるものはその行き先、他は None @test(only_measured_apiset_names_have_hosts) @test(sake::guests apisetimport::the_default_host_matches_windows)
pub(in crate::win) fn apiset_host(module: &str) -> Option<&'static str> {
    let file = crate::win::modules::file_name(module);
    let stem = crate::win::kernel32::library::module_stem(&file);
    if !stem.starts_with("api-ms-") && !stem.starts_with("ext-ms-") {
        return None;
    }
    route_of(stem).map(|route| route.target)
}
