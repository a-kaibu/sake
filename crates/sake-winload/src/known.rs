//! Windows に在る DLL の表。

#[cfg(test)]
mod tests;

use sake_host::HostPath;

/// 一覧の DLL のうち、システムのディレクトリでなく `C:\Windows` にあるもの (TWAIN のデータソースの管理者)。
const IN_WINDOWS: &str = "twain_32.dll";

/// KnownDLLs (32 ビットのプロセス): 実行ファイルと同じ所に同じ名前の DLL があっても、OS のものを使う。
const KNOWN_DLLS: [&str; 34] = [
    "advapi32.dll", "clbcatq.dll", "combase.dll", "comdlg32.dll", "coml2.dll", "difxapi.dll", "gdi32.dll", "gdi32full.dll",
    "gdiplus.dll", "imagehlp.dll", "imm32.dll", "kernel32.dll", "kernelbase.dll", "msctf.dll", "msvcp_win.dll", "msvcrt.dll",
    "normaliz.dll", "nsi.dll", "ntdll.dll", "ole32.dll", "oleaut32.dll", "psapi.dll", "rpcrt4.dll", "sechost.dll",
    "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "ucrtbase.dll", "user32.dll", "win32u.dll", "wldap32.dll",
    "ws2_32.dll", "wow64.dll",
];

/// Windows 実機 (808、Windows 11 26300) で 32 ビットのプロセスが名前だけで探す C:\Windows\SysWOW64 と C:\Windows に
/// ある DLL のファイルの名前 (小文字、一行に一つ、バイト順、2364 個)。docs/measured/kernel32.md の「実在する DLL の一覧」。
const SYSTEM_DLLS: &str = include_str!("system_dlls.txt");

/// 同じ所にある、拡張子が .dll でない読み込めるファイル ([`LISTED_EXTENSIONS`] の .dll の他) の名前 (小文字、一行に一つ、
/// バイト順、53 個)。docs/measured/kernel32.md の「実在する DLL の一覧」。
const SYSTEM_MODULES: &str = include_str!("system_modules.txt");

/// 一覧 ([`SYSTEM_DLLS`] と [`SYSTEM_MODULES`]) を測った拡張子。他の拡張子の名前は、無いことを一覧から言えない。
const LISTED_EXTENSIONS: [&str; 8] = ["dll", "ax", "acm", "cpl", "drv", "ocx", "tsp", "ime"];

/// 名前の DLL が Windows 実機のシステムのディレクトリに無いことの証。[`absent`] だけが作り、
/// LoadLibrary の ERROR_MOD_NOT_FOUND はこれを受け取る関数だけが返す (実在する DLL を「無い」と答えない)。
#[derive(Debug)]
pub struct AbsentDll(());

/// 名前 (小文字、拡張子つき) が KnownDLLs にあるか。
///
/// # 契約
/// - 後: [`KNOWN_DLLS`] の名前だけ真 @test(the_listed_names_are_present_and_never_absent)
#[must_use]
pub fn known(name: &str) -> bool {
    KNOWN_DLLS.contains(&name)
}

/// 名前 (大文字と小文字を区別しない、拡張子つき) の DLL が Windows 実機のシステムのディレクトリに在ると測ったか。
///
/// # 契約
/// - 後: [`SYSTEM_DLLS`] か [`SYSTEM_MODULES`] の行にある名前だけ真 (一覧を測っていない拡張子の名前は偽) @test(the_listed_names_are_present_and_never_absent) @test(system_modules_cover_the_measured_extensions)
#[must_use]
pub fn present(name: &str) -> bool {
    SYSTEM_DLLS.lines().chain(SYSTEM_MODULES.lines()).any(|line| line.eq_ignore_ascii_case(name))
}

/// 道筋 `path` が、Windows 実機のシステムのディレクトリに在る DLL ([`present`]) か。
///
/// # 契約
/// - 後: `C:\Windows\System32` か `C:\Windows\SysWOW64` のすぐ下の、[`IN_WINDOWS`] でない一覧の名前か、`C:\Windows` のすぐ下の [`IN_WINDOWS`] なら真 (どれも大文字と小文字を区別しない) @test(sake::guests searchpath::the_default_host_matches_windows) @test(system_dlls_live_in_their_directories)
#[must_use]
pub fn placed(path: &HostPath) -> bool {
    let Some(parts) = path.parts().iter().map(|part| part.as_str().map(str::to_ascii_lowercase)).collect::<Option<Vec<String>>>() else { return false };
    match parts.iter().map(String::as_str).collect::<Vec<&str>>().as_slice() {
        ["windows", file] => *file == IN_WINDOWS,
        ["windows", "system32" | "syswow64", file] => *file != IN_WINDOWS && present(file),
        _ => false,
    }
}

/// 名前 (大文字と小文字を区別しない) の DLL が Windows 実機のシステムのディレクトリに無いことの証。
///
/// # 契約
/// - 拒む: 在る名前と、一覧を測っていない拡張子の名前は `None`
/// - 後: 拡張子が無いか [`LISTED_EXTENSIONS`] で、どちらの行にも無い名前だけ証を返す @test(the_listed_names_are_present_and_never_absent) @test(system_modules_cover_the_measured_extensions)
#[must_use]
pub fn absent(name: &str) -> Option<AbsentDll> {
    let listed = name.rsplit_once('.').is_none_or(|(_, extension)| LISTED_EXTENSIONS.iter().any(|listed| listed.eq_ignore_ascii_case(extension)));
    (listed && !present(name)).then_some(AbsentDll(()))
}
