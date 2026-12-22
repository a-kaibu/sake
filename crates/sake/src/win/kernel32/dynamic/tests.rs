//! 動的な読み込みの試験。

use super::routes::{After, ROUTES, route_of};
use crate::win::error::WinError;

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
        assert_eq!(super::paths::system32_file(path), file, "{path}");
    }
}

/// riched32 の最後の読み込みと、riched32 が読み込まれている間の riched20 を放すのは測っていない。riched32 を二つ
/// 読み込んだ一つ目、読み込んでいない DLL、実行ファイルが import する DLL、他の DLL は放せる。
#[test]
fn class_dll_release_is_refused_only_where_unmeasured() {
    let module = |loads| super::TableModule { base: None, imported: false, resolved: false, loads, path: None, measured_set: None };
    let mut modules = super::TableModules::new();
    modules.insert("riched32".to_owned(), module(1));
    modules.insert("riched20".to_owned(), module(1));
    modules.insert("winmm".to_owned(), module(1));
    assert!(super::class_dll_release_unmeasured(&modules, "riched32"));
    assert!(super::class_dll_release_unmeasured(&modules, "riched20"));
    assert!(!super::class_dll_release_unmeasured(&modules, "winmm"));
    assert!(super::loaded_companion(&modules, "riched20"));
    assert!(!super::loaded_companion(&modules, "riched32"));
    // 実行ファイルが import する comctl32 は riched32 の後でも放せる (体験版 2061 の FreeLibrary)。
    modules.insert("comctl32".to_owned(), super::TableModule { imported: true, ..module(2) });
    assert!(!super::class_dll_release_unmeasured(&modules, "comctl32"));
    modules.insert("comctl32".to_owned(), module(1));
    assert!(super::class_dll_release_unmeasured(&modules, "comctl32"));
    modules.insert("riched32".to_owned(), module(2));
    assert!(!super::class_dll_release_unmeasured(&modules, "riched32"));
    assert!(super::class_dll_release_unmeasured(&modules, "riched20"));
    modules.insert("riched32".to_owned(), module(0));
    assert!(!super::class_dll_release_unmeasured(&modules, "riched32"));
    assert!(!super::class_dll_release_unmeasured(&modules, "riched20"));
    assert!(!super::loaded_companion(&modules, "riched20"));
}

#[test]
fn the_loaded_paths_keep_the_measured_spelling() {
    assert_eq!(super::named_path("user32", "user32"), r"C:\Windows\System32\user32.DLL");
    assert_eq!(super::named_path("ksproxy.ax", "Ksproxy.ax"), r"C:\Windows\SYSTEM32\Ksproxy.ax");
    assert_eq!(super::named_path("advapi32", "advapi32"), r"C:\Windows\System32\advapi32.DLL");
    assert_eq!(super::named_path("kernel32", "kernel32.dll"), r"C:\Windows\System32\kernel32.dll");
    assert_eq!(super::named_path("usp10", "usp10.dll"), r"C:\Windows\SYSTEM32\usp10.dll");
    assert!(super::RESIDENT.iter().all(|(_, path)| path.starts_with(r"C:\Windows\")));
}

#[test]
fn the_measured_routes_are_unique_and_keep_errors() {
    for pair in ROUTES.windows(2) {
        assert!(pair.first().map(|route| route.name) < pair.get(1).map(|route| route.name), "{pair:?}");
    }
    for route in &ROUTES {
        assert!(route_of(route.name).is_some_and(|found| found.name == route.name && found.target == route.target), "{}", route.name);
        let (system32, plain) = match route.name {
            "api-ms-win-core-winrt-l1-1-0" => (After::Set(WinError::FILE_NOT_FOUND), After::Set(WinError::FILE_NOT_FOUND)),
            "api-ms-win-core-com-l1-1-1" => (After::Unmeasured, After::Set(WinError::FILE_NOT_FOUND)),
            "user32" => (After::Set(WinError::SXS_KEY_NOT_FOUND), After::Keep),
            _ => (After::Keep, After::Keep),
        };
        assert_eq!((route.after(true), route.after(false)), (system32, plain), "{}", route.name);
    }
    assert!(route_of("api-ms-win-core-unmeasured-l1-1-0").is_none());
}
