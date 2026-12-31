//! 名前を所の並びから探す処理 ([`sake_winfiles::searchpath`]) の触る所を、呼び出しの文脈にする。

use sake_winapi::step::Halt;
pub use sake_winfiles::searchpath::{SearchPaths, find, need_current_directory_for_exe_path_a, need_current_directory_for_exe_path_w, search_path_a, search_path_w, standard_dirs, system_dirs};

use crate::host::HostPath;
use crate::win::Windows;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::look::kind_of;
use crate::win::kernel32::path::Ending;

/// 一覧の DLL のうち、システムのディレクトリでなく `C:\Windows` にあるもの (TWAIN のデータソースの管理者)。
const IN_WINDOWS: &str = "twain_32.dll";

/// 道筋 `path` が、Windows 実機のシステムのディレクトリに在る DLL ([`Windows::present_dll`]) か。
///
/// # 契約
/// - 後: `C:\Windows\System32` か `C:\Windows\SysWOW64` のすぐ下の、[`IN_WINDOWS`] でない一覧の名前か、`C:\Windows` のすぐ下の [`IN_WINDOWS`] なら真 (どれも大文字と小文字を区別しない) @test(sake::guests searchpath::the_default_host_matches_windows) @test(system_dlls_live_in_their_directories)
fn is_system_dll(path: &HostPath) -> bool {
    let Some(parts) = path.parts().iter().map(|part| part.as_str().map(str::to_ascii_lowercase)).collect::<Option<Vec<String>>>() else { return false };
    match parts.iter().map(String::as_str).collect::<Vec<&str>>().as_slice() {
        ["windows", file] => *file == IN_WINDOWS,
        ["windows", "system32" | "syswow64", file] => *file != IN_WINDOWS && Windows::present_dll(file),
        _ => false,
    }
}

/// 呼び出しの文脈を、名前を探す処理の触る所にする。
pub fn search_paths<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn SearchPaths {
    ctx
}

impl SearchPaths for Ctx<'_, '_, Kernel32> {
    fn exe_path(&self) -> &[u8] {
        &self.dll().process_text.exe_ansi
    }

    fn present(&mut self, path: &HostPath, ending: Ending) -> Result<bool, Halt> {
        Ok(kind_of(self, path, ending)?.is_ok())
    }

    fn system_dll(&self, path: &HostPath) -> bool {
        is_system_dll(path)
    }
}

#[cfg(test)]
mod tests {
    use super::is_system_dll;
    use crate::host::HostPath;
    use crate::text::Wtf8;

    #[test]
    fn system_dlls_live_in_their_directories() {
        let path = |parts: &[&str]| HostPath::new(parts.iter().map(|part| Wtf8::from(*part)).collect());
        for found in [&["Windows", "SYSTEM32", "Kernel32.DLL"][..], &["windows", "syswow64", "user32.dll"], &["Windows", "TWAIN_32.dll"]] {
            assert!(is_system_dll(&path(found)), "{found:?}");
        }
        for absent in [&["Windows", "kernel32.dll"][..], &["Windows", "System32", "twain_32.dll"], &["Windows", "System32", "kernel32"], &["System32", "kernel32.dll"], &["Windows", "System32", "missing.tmp"], &[]] {
            assert!(!is_system_dll(&path(absent)), "{absent:?}");
        }
    }
}
