//! 動的な読み込みの試験。

use super::routes::{First, ROUTES, first_load, route_of};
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
        let first = match route.target {
            "combase" => First::Set(WinError::FILE_NOT_FOUND),
            "user32" => First::Set(WinError::SXS_KEY_NOT_FOUND),
            _ => First::Keep,
        };
        assert_eq!(first_load(route.target), first, "{}", route.name);
    }
    assert!(route_of("api-ms-win-core-unmeasured-l1-1-0").is_none());
}

/// 回送先が一度読み込むと放さない DLL (user32) なら、名前を引き当てた後は放さないものになる。放せる回送先 (xaudio2_9) と、回送でない DLL は何も残さない。
#[test]
fn forwarded_kept_dlls_stay() {
    for (stem, stays) in [("usp10", true), ("xaudio2_8", false), ("winmm", false)] {
        let mut modules = super::TableModules::new();
        super::forwarding::keep(&mut modules, stem);
        let kept = |name: &str| modules.get(name).is_some_and(|module| module.imported);
        assert_eq!((kept("user32"), kept("gdi32"), modules.is_empty()), (stays, stays, !stays), "{stem}");
    }
}

/// 回送の DLL は、どれも表の DLL で、回送先の一緒に読み込まれる DLL を測ってある。
#[test]
fn every_forwarding_names_a_measured_dll() {
    for known in super::forwarding::FORWARDING {
        assert!(crate::win::api::Dll::named(known.name).is_some(), "{}", known.name);
        assert!(crate::win::companions::closure(known.brings).is_some(), "{}", known.brings);
    }
}
