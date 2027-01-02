//! 測った一覧をそのまま持ち、在る DLL を「無い」と答えない。

use proptest::prelude::*;
use sake_host::HostPath;
use sake_text::Wtf8;

use super::{KNOWN_DLLS, LISTED_EXTENSIONS, SYSTEM_DLLS, SYSTEM_MODULES, absent, known, placed, present};

/// 808 で測った一覧 (PowerShell が名前を改行でつないだもの) をそのまま持ち、バイト順で一つずつ並ぶ。
#[test]
fn system_dlls_are_the_measured_sorted_names() {
    let names: Vec<&str> = SYSTEM_DLLS.lines().collect();
    assert_eq!(names.len(), 2364);
    assert!(names.windows(2).all(|pair| pair[0] < pair[1]), "バイト順で重ならない");
    assert!(names.iter().all(|name| name.as_bytes().ends_with(b".dll") && !name.bytes().any(|byte| byte.is_ascii_uppercase())));
    for (name, missing) in [("riched32.dll", false), ("riched20.dll", false), ("msftedit.dll", false), ("kernel32.dll", false), ("sake_no_such_library.dll", true), ("riched32", true)] {
        assert_eq!(absent(name).is_some(), missing, "{name}");
        assert_eq!(present(name), !missing, "{name}");
    }
}

/// .dll でないシステムのファイルの一覧も測ったまま。ksproxy.ax を「無い」と答えず、一覧の無い拡張子も「無い」と答えない。
#[test]
fn system_modules_cover_the_measured_extensions() {
    let names: Vec<&str> = SYSTEM_MODULES.lines().collect();
    assert_eq!(names.len(), 53);
    assert!(names.windows(2).all(|pair| pair[0] < pair[1]), "バイト順で重ならない");
    for name in &names {
        let extension = name.rsplit_once('.').map(|(_, extension)| extension);
        assert!(extension.is_some_and(|extension| extension != "dll" && LISTED_EXTENSIONS.contains(&extension)), "{name}");
    }
    for extension in LISTED_EXTENSIONS {
        assert!(absent(&format!("sake_no_such_library.{extension}")).is_some(), "{extension}");
    }
    for extension in ["exe", "xyz"] {
        assert!(absent(&format!("sake_no_such_library.{extension}")).is_none(), "{extension}");
        assert!(!present(&format!("sake_no_such_library.{extension}")), "{extension}");
    }
}

proptest! {
    /// 一覧の名前は、どんな大文字と小文字の綴りでも在る。KnownDLLs は綴りのままの名前だけ。
    #[test]
    fn the_listed_names_are_present_and_never_absent(index in 0usize..2417, upper: u64, stem in "[a-z]{1,3}[0-9]{6}", listed: bool) {
        let name = SYSTEM_DLLS.lines().chain(SYSTEM_MODULES.lines()).nth(index).ok_or_else(|| TestCaseError::fail("一覧の数"))?;
        let spelled: String = name.chars().enumerate().map(|(at, letter)| if upper >> (at % 64) & 1 == 1 { letter.to_ascii_uppercase() } else { letter }).collect();
        prop_assert!(present(&spelled) && absent(&spelled).is_none());
        prop_assert_eq!(known(name), SYSTEM_DLLS.lines().any(|line| line == name) && KNOWN_DLLS.contains(&name));
        let other = format!("{stem}.{}", if listed { "dll" } else { "exe" });
        prop_assert!(!present(&other) && !known(&other));
        prop_assert_eq!(absent(&other).is_some(), listed);
    }
}

#[test]
fn system_dlls_live_in_their_directories() {
    let path = |parts: &[&str]| HostPath::new(parts.iter().map(|part| Wtf8::from(*part)).collect());
    for found in [&["Windows", "SYSTEM32", "Kernel32.DLL"][..], &["windows", "syswow64", "user32.dll"], &["Windows", "TWAIN_32.dll"]] {
        assert!(placed(&path(found)), "{found:?}");
    }
    for absent in [&["Windows", "kernel32.dll"][..], &["Windows", "System32", "twain_32.dll"], &["Windows", "System32", "kernel32"], &["System32", "kernel32.dll"], &["Windows", "System32", "missing.tmp"], &[]] {
        assert!(!placed(&path(absent)), "{absent:?}");
    }
}
