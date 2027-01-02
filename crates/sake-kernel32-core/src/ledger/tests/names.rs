//! 名前とパスの綴り、名前の道の試験。

use std::borrow::Cow;

use proptest::prelude::*;

use crate::error::WinError;
use crate::ledger::names::{compared, file_name, module_file, module_stem};
use crate::ledger::naming::{backslashed, named_path, system32_file};
use crate::ledger::paths::{NAMED_DLLS, RESIDENT, named_dll};
use crate::ledger::routes::{First, ROUTES, apiset_host, first_load, route_of};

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
        assert_eq!(system32_file(path), file, "{path}");
    }
}

/// 名前で読み込むと、Windows は渡した綴りのまま System32 の下のパスを覚え、拡張子が無ければ ".DLL" を足す
/// (guest/loadexw.golden の user32 → user32.DLL)。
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
        assert_eq!(named_path(stem, text, false), path, "{stem}");
    }
    assert!(named_path("comctl32", "comctl32", true).contains("_6.0.26100."));
    assert!(RESIDENT.iter().all(|(_, path)| path.starts_with(r"C:\Windows\")));
}

/// 測った名前は昇順で一つずつ、引けば同じ道。最後のエラーを変えるのは winrt (どちらの旗も
/// ERROR_FILE_NOT_FOUND)、com (旗 0 で ERROR_FILE_NOT_FOUND、LOAD_LIBRARY_SEARCH_SYSTEM32 は測っていない。guest/apisetcom.golden) と
/// user32 (LOAD_LIBRARY_SEARCH_SYSTEM32 だけ ERROR_SXS_KEY_NOT_FOUND) だけ (guest/loadexw.golden)。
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

/// 道のある API の集まりの名前だけに行き先があり、大文字と小文字と拡張子の有無を区別しない。
#[test]
fn only_measured_apiset_names_have_hosts() {
    assert_eq!(apiset_host("API-MS-Win-Core-Synch-l1-2-0.dll"), Some("kernelbase"));
    assert_eq!(apiset_host("api-ms-win-core-processthreads-l1-1-2"), Some("kernel32"));
    assert_eq!(apiset_host("api-ms-win-core-unmeasured-l1-1-0.dll"), None);
    assert_eq!(apiset_host("kernel32.dll"), None);
}

/// 探す名前は小文字で拡張子つき。もうその形の名前は写さない。
#[test]
fn a_search_name_is_borrowed_when_already_in_shape() {
    for (written, name) in [("KERNEL32.dll", "kernel32.dll"), ("User32", "user32.dll"), ("gdi32", "gdi32.dll"), ("Winspool.DRV", "winspool.drv"), ("sake.dll", "sake.dll")] {
        let found = file_name(written);
        assert_eq!(found, name);
        assert_eq!(matches!(found, Cow::Borrowed(_)), written == name, "{written}");
    }
}

proptest! {
    /// 探す名前は、もう一度読み替えても同じで、大文字と小文字を区別しない。終わりの "." は拡張子が無い印として外れ、ファイルの名前と DLL の
    /// 名前は互いに戻せる。
    #[test]
    fn searched_names_are_settled(stem in "[a-z][a-z0-9_-]{0,12}", raised in any::<bool>()) {
        let written = if raised { stem.to_ascii_uppercase() } else { stem.clone() };
        let file = file_name(&written).into_owned();
        prop_assert_eq!(&file, &module_file(&stem));
        prop_assert_eq!(file_name(&file), Cow::Borrowed(file.as_str()));
        prop_assert_eq!(module_stem(&file), &stem);
        prop_assert_eq!(compared(&written).into_owned(), file.clone());
        prop_assert_eq!(compared(&[written.as_str(), "."].concat()).into_owned(), stem.clone());
        prop_assert_eq!(module_file(&[stem.as_str(), ".ax"].concat()), [stem.as_str(), ".ax"].concat());
    }

    /// 覚えるパスは渡した綴りで終わり、System32 の下の一つの名前だけが、ディレクトリの綴りと区切りを問わず取り出せる。
    #[test]
    fn paths_keep_the_given_spelling(stem in "[A-Za-z][A-Za-z0-9_]{0,10}", dotted in any::<bool>(), version6 in any::<bool>(), slash in any::<bool>()) {
        let text = if dotted { [stem.as_str(), ".dll"].concat() } else { stem.clone() };
        let path = named_path(&stem.to_ascii_lowercase(), &text, version6);
        let spelled = if dotted { text } else { [text.as_str(), ".DLL"].concat() };
        prop_assert!(path.starts_with(r"C:\Windows\") && path.ends_with(&spelled));
        if stem.eq_ignore_ascii_case("comctl32") {
            return Ok(());
        }
        prop_assert_eq!(system32_file(&path), path.rsplit('\\').next());
        let slashed = if slash { path.replace('\\', "/") } else { path.clone() };
        prop_assert_eq!(system32_file(&slashed), system32_file(&path));
        prop_assert_eq!(backslashed(&slashed), path);
    }

    /// 表から引くものは、どれも同じ名前の行で、表に無い名前は引けない。
    #[test]
    fn tables_answer_only_their_names(at in any::<proptest::sample::Index>(), other in "[a-z][a-z0-9.-]{0,16}") {
        let known = at.get(&ROUTES);
        for name in [known.name, at.get(&NAMED_DLLS).name, other.as_str()] {
            let route = route_of(name);
            prop_assert_eq!(route.is_some(), ROUTES.iter().any(|route| route.name == name));
            prop_assert!(route.is_none_or(|route| route.name == name));
            let api_set = name.starts_with("api-ms-") || name.starts_with("ext-ms-");
            prop_assert_eq!(apiset_host(name), route.filter(|_| api_set).map(|route| route.target));
            prop_assert_eq!(named_dll(name).map(|dll| dll.name), NAMED_DLLS.iter().find(|dll| dll.name == name).map(|dll| dll.name));
        }
    }
}
