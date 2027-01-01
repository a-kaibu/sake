//! `LoadLibraryExW` で測った名前の道 (guest/loadexw.golden・guest/apisetcom.golden・guest/winrtinit.golden)。

use crate::error::WinError;

/// `LoadLibraryExW` で測った名前一つ: 名前 (小文字、".dll" を外す) と、読み込む DLL (".dll" を外す)。
#[derive(Clone, Copy, Debug)]
pub struct Route {
    /// 名前。
    pub name: &'static str,
    /// 読み込む DLL。
    pub target: &'static str,
}

/// 名前 `name` から DLL `target` への道。
///
/// # 契約
/// - 後: その名前と行き先の道 @test(sake::guests loadexw::the_default_host_matches_windows)
const fn route(name: &'static str, target: &'static str) -> Route {
    Route { name, target }
}

/// `LoadLibraryExW` で測った名前 (guest/loadexw.golden・guest/apisetcom.golden・guest/winrtinit.golden・guest/x64proc.golden)。
pub const ROUTES: [Route; 43] = [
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
    route("crypt32", "crypt32"),
    route("d2d1", "d2d1"),
    route("d3d11", "d3d11"),
    route("dwmapi", "dwmapi"),
    route("dwrite", "dwrite"),
    route("ext-ms-win-kernel32-package-current-l1-1-0", "kernel.appcore"),
    route("ext-ms-win-ntuser-dialogbox-l1-1-0", "user32"),
    route("ext-ms-win-ntuser-windowstation-l1-1-0", "user32"),
    route("imm32", "imm32"),
    route("kernel32", "kernel32"),
    route("kernelbase", "kernelbase"),
    route("msimg32", "msimg32"),
    route("psapi", "psapi"),
    route("shcore", "shcore"),
    route("shlwapi", "shlwapi"),
    route("user32", "user32"),
    route("uxtheme", "uxtheme"),
    route("version", "version"),
    route("wintrust", "wintrust"),
];

/// 測った名前 `stem` の道。
///
/// # 契約
/// - 拒む: 測っていない名前は None
/// - 後: 同じ名前の道 (名前は表で一つずつ) @test(the_measured_routes_are_unique_and_keep_errors)
#[must_use]
pub fn route_of(stem: &str) -> Option<&'static Route> {
    ROUTES.iter().find(|route| route.name == stem)
}

/// import 表の名前 `module` が API の集まりの名前なら、その行き先の DLL (".dll" を外す)。Windows の読み込みは、API の集まりの
/// 名前をファイルより先に行き先へ読み替える (guest/apisetimport.golden)。
///
/// # 契約
/// - 後: `api-ms-`・`ext-ms-` の名前で道のあるものはその行き先、他は None @test(only_measured_apiset_names_have_hosts) @test(sake::guests apisetimport::the_default_host_matches_windows)
#[must_use]
pub fn apiset_host(module: &str) -> Option<&'static str> {
    let file = super::names::file_name(module);
    let stem = super::names::module_stem(&file);
    if !stem.starts_with("api-ms-") && !stem.starts_with("ext-ms-") {
        return None;
    }
    route_of(stem).map(|route| route.target)
}

/// LOAD_LIBRARY_SEARCH_SYSTEM32
pub const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;

/// 行き先の DLL が Windows で初めて読み込まれたときの最後のエラー。読み込んであった DLL の名前を読んでも最後のエラーは変わらない
/// (guest/loadexw.golden の user32 の旗 0、guest/winrtinit.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum First {
    /// 変えない。
    Keep,
    /// この値にする。
    Set(WinError),
}

/// DLL `target` (".dll" を外した小文字) が初めて読み込まれたときの最後のエラー。
///
/// # 契約
/// - 後: combase と dwmapi は ERROR_FILE_NOT_FOUND、user32 は ERROR_SXS_KEY_NOT_FOUND、uxtheme・d2d1・d3d11・wintrust は 0、comctl32 は ERROR_MOD_NOT_FOUND、dwrite は ERROR_INSUFFICIENT_BUFFER、他は変えない @test(sake::guests loadexw::the_default_host_matches_windows) @test(sake::guests apisetcom::the_default_host_matches_windows) @kani(load_ex_routes)
#[must_use]
pub const fn first_load(target: &str) -> First {
    match target.as_bytes() {
        b"combase" | b"dwmapi" => First::Set(WinError::FILE_NOT_FOUND),
        b"comctl32" => First::Set(WinError::MOD_NOT_FOUND),
        b"user32" => First::Set(WinError::SXS_KEY_NOT_FOUND),
        b"d2d1" | b"d3d11" | b"uxtheme" | b"wintrust" => First::Set(WinError::SUCCESS),
        b"dwrite" => First::Set(WinError::INSUFFICIENT_BUFFER),
        _ => First::Keep,
    }
}

/// `LoadLibraryExW` の旗 `flags` を測ったか (0 と LOAD_LIBRARY_SEARCH_SYSTEM32。どちらも測った名前の答えは同じ)。
///
/// # 契約
/// - 後: 0 か LOAD_LIBRARY_SEARCH_SYSTEM32 なら真、他は偽 @kani(load_ex_routes)
#[must_use]
pub const fn measured_flags(flags: u32) -> bool {
    matches!(flags, 0 | LOAD_LIBRARY_SEARCH_SYSTEM32)
}

/// 表の DLL を完全な名前で初めて読み込んだときの最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreshError {
    /// 変えない。
    Kept,
    /// この値にする。
    Set(WinError),
    /// 測っていない。
    Unmeasured,
}

/// 表の DLL `stem` を完全な名前で初めて読み込んだときの最後のエラー。
///
/// Windows 実機 (guest/loadfull.golden) は
/// version.dll と usp10.dll (guest/loadusp.golden) と sfc.dll (guest/loadsfc.golden) では変えず、user32.dll では ERROR_SXS_KEY_NOT_FOUND にする。
///
/// # 契約
/// - 後: sfc と version と usp10 は変えない、user32 は ERROR_SXS_KEY_NOT_FOUND、他は測っていない @test(sake::guests loadfull::the_default_host_matches_windows) @test(sake::guests loadusp::the_default_host_matches_windows) @test(sake::guests loadsfc::the_default_host_matches_windows) @kani(full_name_fresh_errors)
#[must_use]
pub const fn full_name_fresh(stem: &str) -> FreshError {
    match stem.as_bytes() {
        b"sfc" | b"usp10" | b"version" => FreshError::Kept,
        b"user32" => FreshError::Set(WinError::SXS_KEY_NOT_FOUND),
        _ => FreshError::Unmeasured,
    }
}
