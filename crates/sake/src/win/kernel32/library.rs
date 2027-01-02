//! 表の DLL の名前。

use sake_kernel32_core::ledger::classes::CLASS_DLLS;
pub use sake_kernel32_core::ledger::names::{module_file, module_stem};
use sake_kernel32_core::ledger::paths::named_dll;

/// 互換層が名前 `module` の DLL を作るか ([`crate::win::api::Dll`] にあるか、読み込みとウィンドウのクラスだけを作る
/// [`CLASS_DLLS`] の DLL か、読み込みと名前だけを作る [`NAMED_DLLS`] の DLL か)。
///
/// # 契約
/// - 後: `module` が関数かインターフェイスを作る DLL か、クラスだけの DLL か、名前だけの DLL なら true @test(sake::guests loaddx43::the_default_host_matches_windows) @test(sake::guests modules::the_default_host_matches_windows) @test(sake::guests loadpairs::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows) @test(sake::guests loaddmo::the_default_host_matches_windows)
#[must_use]
pub fn served(module: &str) -> bool {
    crate::win::api::Dll::named(module).is_some()
        || CLASS_DLLS.iter().any(|class| class.name == module)
        || named_dll(module).is_some()
}

#[cfg(test)]
mod tests {
    use sake_kernel32_core::ledger::paths::NAMED_DLLS;

    use super::module_file;
    use super::module_stem;
    use super::served;

    /// 名前を測ったどの DLL も、名前からファイルの名前を作って戻せる。関数の無い DLL は名前を測ったものだけを作る。
    #[test]
    fn module_files_are_the_inverse_of_stems() {
        for (stem, _) in crate::win::exports::WINDOWS_EXPORTS {
            assert_eq!(module_stem(&module_file(stem)), stem);
        }
        assert_eq!(module_file("ksproxy.ax"), "ksproxy.ax");
        assert_eq!(module_file("kernel.appcore"), "kernel.appcore.dll");
        for stem in NAMED_DLLS.map(|dll| dll.name) {
            assert!(served(stem), "{stem}");
            assert!(crate::win::api::Dll::named(stem).is_none(), "{stem} は関数の表を持つ");
            assert_eq!(crate::win::exports::exported(stem, "sake_no_such_function"), Some(false), "{stem} の名前を測っていない");
        }
        assert!(!served("ksproxy"));
    }
}
