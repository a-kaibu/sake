//! 動的な読み込みの試験。

use sake::win::error::WinError;
use sake::win::kernel32::dynamic::routes::{ROUTES, route_of};
use crate::dynamic::routes::{First, first_load};

/// 測った名前は昇順で一つずつ、引けば同じ道。最後のエラーを変えるのは winrt (どちらの旗も
/// ERROR_FILE_NOT_FOUND)、com (旗 0 で ERROR_FILE_NOT_FOUND、LOAD_LIBRARY_SEARCH_SYSTEM32 は測っていない。guest/apisetcom.golden) と
/// user32 (LOAD_LIBRARY_SEARCH_SYSTEM32 だけ ERROR_SXS_KEY_NOT_FOUND) だけ (guest/loadexw.golden)。
/// 名前で読み込むと、Windows は渡した綴りのまま System32 の下のパスを覚え、拡張子が無ければ ".DLL" を足す
/// (guest/loadexw.golden の user32 → user32.DLL)。
/// 体験版の `C:\Windows\system32\usp10.dll` は名前だけを取り出し、他の形 (別のディレクトリ、深い道、空の名前、
/// 別のドライブ) は取り出さない。
#[test]
fn system32_names_split_like_the_trial() {
    for (path, file) in [
        (r"C:\Windows\system32\usp10.dll", Some("usp10.dll")),
        ("c:/WINDOWS/System32/usp10.dll", Some("usp10.dll")),
        (r"C:\Windows\usp10.dll", None),
        (r"C:\Windows\system32\sub\usp10.dll", None),
        (r"C:\Windows\system32\", None),
        (r"D:\Windows\system32\usp10.dll", None),
        ("usp10.dll", None),
    ] {
        assert_eq!(crate::dynamic::paths::system32_file(path), file, "{path}");
    }
}

/// riched32 と riched20 の最後の読み込みと、riched32 が読み込まれている間の riched20 を放すのは測っていない。二つ
/// 読み込んだ一つ目、読み込んでいない DLL、実行ファイルが import する DLL、他の DLL は放せる。
#[test]
fn class_dll_release_is_refused_only_where_unmeasured() {
    let module = |loads| sake::win::kernel32::dynamic::TableModule { base: None, imported: false, resolved: false, loads, path: None, measured_set: None };
    let imported = |loads| sake::win::kernel32::dynamic::TableModule { imported: true, ..module(loads) };
    let check = |riched32: u32, riched20: u32, comctl32: sake::win::kernel32::dynamic::TableModule, refused: &[&str], companion: bool| {
        let mut modules = sake::win::kernel32::dynamic::TableModules::new();
        for (name, state) in [("riched32", module(riched32)), ("riched20", module(riched20)), ("winmm", module(1)), ("comctl32", comctl32)] {
            modules.insert(name.to_owned(), state);
        }
        for stem in ["riched32", "riched20", "winmm", "comctl32"] {
            assert_eq!(crate::dynamic::class_dll_release_unmeasured(&modules, stem), refused.contains(&stem), "{riched32} {riched20} {stem}");
        }
        assert_eq!(crate::dynamic::loaded_companion(&modules, "riched20"), companion);
        assert!(!crate::dynamic::loaded_companion(&modules, "riched32"));
    };
    check(1, 1, module(1), &["riched32", "riched20", "comctl32"], true);
    // 実行ファイルが import する comctl32 は riched32 の後でも放せる (体験版 2061 の FreeLibrary)。
    check(1, 1, imported(2), &["riched32", "riched20"], true);
    check(2, 1, imported(2), &["riched20"], true);
    check(0, 1, imported(2), &["riched20"], false);
    check(0, 2, imported(2), &[], false);
}

/// SetDefaultDllDirectories が受け付けるのは探す所の旗の組だけで、実行ファイルと同じ所は APPLICATION_DIR か DEFAULT_DIRS が足す。
#[test]
fn the_default_directories_accept_only_search_flags() {
    for flags in 0..=0x3FFF_u32 {
        let accepted = flags != 0 && flags & !0x3E00 == 0;
        assert_eq!(crate::dynamic::leaves_out_the_exe_dir(flags), accepted.then_some(flags & 0x1200 == 0), "{flags:#x}");
    }
    assert_eq!(crate::dynamic::leaves_out_the_exe_dir(u32::MAX), None);
}

#[test]
fn the_loaded_paths_keep_the_measured_spelling() {
    let cases = [
        (("user32", "user32"), r"C:\Windows\System32\user32.DLL"),
        (("ksproxy.ax", "Ksproxy.ax"), r"C:\Windows\SYSTEM32\Ksproxy.ax"),
        (("advapi32", "advapi32"), r"C:\Windows\System32\advapi32.DLL"),
        (("kernel32", "kernel32.dll"), r"C:\Windows\System32\kernel32.dll"),
        (("usp10", "usp10.dll"), r"C:\Windows\SYSTEM32\usp10.dll"),
        (("uxtheme", "uxtheme"), r"C:\Windows\SYSTEM32\uxtheme.DLL"),
        (("comctl32", "comctl32"), r"C:\Windows\WinSxS\x86_microsoft.windows.common-controls_6595b64144ccf1df_5.82.26100.32860_none_bd20e741783c2837\comctl32.DLL"),
    ];
    for ((stem, text), path) in cases {
        assert_eq!(crate::dynamic::paths::named_path(stem, text, false), path, "{stem}");
    }
    assert!(crate::dynamic::paths::named_path("comctl32", "comctl32", true).contains("_6.0.26100."));
    assert!(sake::win::kernel32::dynamic::paths::RESIDENT.iter().all(|(_, path)| path.starts_with(r"C:\Windows\")));
}

#[test]
fn the_measured_routes_are_unique_and_keep_errors() {
    for pair in ROUTES.windows(2) {
        assert!(pair.first().map(|route| route.name) < pair.get(1).map(|route| route.name), "{pair:?}");
    }
    for route in &ROUTES {
        assert!(route_of(route.name).is_some_and(|found| found.name == route.name && found.target == route.target), "{}", route.name);
        let first = match route.target {
            "combase" | "dwmapi" => First::Set(WinError::FILE_NOT_FOUND),
            "comctl32" => First::Set(WinError::MOD_NOT_FOUND),
            "user32" => First::Set(WinError::SXS_KEY_NOT_FOUND),
            "d2d1" | "d3d11" | "uxtheme" | "wintrust" => First::Set(WinError::SUCCESS),
            "dwrite" => First::Set(WinError::INSUFFICIENT_BUFFER),
            _ => First::Keep,
        };
        assert_eq!(first_load(route.target), first, "{}", route.name);
    }
    assert!(route_of("api-ms-win-core-unmeasured-l1-1-0").is_none());
}
