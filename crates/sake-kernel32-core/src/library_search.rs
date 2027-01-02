//! パスを含む名前の読み込みで、依存の DLL を探す所を決める旗 (LoadLibraryEx の LOAD_WITH_ALTERED_SEARCH_PATH と
//! LOAD_LIBRARY_SEARCH_*)。Windows 実機 guest/loadsearch.golden。

/// LOAD_WITH_ALTERED_SEARCH_PATH
const ALTERED: u32 = 0x8;
/// LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR
const DLL_LOAD_DIR: u32 = 0x100;
/// LOAD_LIBRARY_SEARCH_APPLICATION_DIR
const APPLICATION_DIR: u32 = 0x200;
/// LOAD_LIBRARY_SEARCH_USER_DIRS
const USER_DIRS: u32 = 0x400;
/// LOAD_LIBRARY_SEARCH_SYSTEM32
const SYSTEM32: u32 = 0x800;
/// LOAD_LIBRARY_SEARCH_DEFAULT_DIRS
const DEFAULT_DIRS: u32 = 0x1000;
/// 探す所を指す旗の全て。
const SEARCHES: u32 = DLL_LOAD_DIR | APPLICATION_DIR | USER_DIRS | SYSTEM32 | DEFAULT_DIRS;

/// 依存の DLL を探す所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    /// 旗 0。
    Standard,
    /// LOAD_WITH_ALTERED_SEARCH_PATH。
    Altered,
    /// LOAD_LIBRARY_SEARCH_*。
    Flagged {
        /// 読み込む DLL のディレクトリを探すか。
        dll_dir: bool,
        /// 実行ファイルのディレクトリを探すか。
        exe_dir: bool,
    },
    /// ALTERED と LOAD_LIBRARY_SEARCH_* の組み合わせ。探す所が決まらないので、読み込んでいない依存を探すことになったら
    /// ERROR_INVALID_PARAMETER で失敗し、探さずに済めば読み込める。
    Conflicting,
}

/// 旗の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// この所から探す。
    From(From),
    /// ERROR_INVALID_PARAMETER で失敗する。
    Invalid,
}

/// パスを含む名前 `name` を旗 `flags` で読み込むときの探し方。探し方でない旗があれば `None`。
///
/// # 契約
/// - 後: 0 と ALTERED はその探し方。LOAD_LIBRARY_SEARCH_* だけならその所。ALTERED との組み合わせは完全な名前なら
///   [`From::Conflicting`]。完全でない名前の組み合わせと DLL_LOAD_DIR は [`Asked::Invalid`] @test(sake::guests loadsearch::the_default_host_matches_windows) @test(search_flags_name_their_directories)
#[must_use]
pub fn asked(flags: u32, name: &str) -> Option<Asked> {
    if flags == 0 {
        return Some(Asked::From(From::Standard));
    }
    if flags == ALTERED {
        return Some(Asked::From(From::Altered));
    }
    if flags & SEARCHES == 0 || flags & !(SEARCHES | ALTERED) != 0 {
        return None;
    }
    if flags & (ALTERED | DLL_LOAD_DIR) != 0 && !complete(name) {
        return Some(Asked::Invalid);
    }
    if flags & ALTERED != 0 {
        return Some(Asked::From(From::Conflicting));
    }
    Some(Asked::From(From::Flagged { dll_dir: flags & DLL_LOAD_DIR != 0, exe_dir: flags & (APPLICATION_DIR | DEFAULT_DIRS) != 0 }))
}

/// ドライブから始まる完全な名前か、UNC の名前か。
fn complete(name: &str) -> bool {
    let separator = |byte: &u8| matches!(byte, b'\\' | b'/');
    match name.as_bytes() {
        [drive, b':', third, ..] => drive.is_ascii_alphabetic() && separator(third),
        [first, second, ..] => separator(first) && separator(second),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{ALTERED, APPLICATION_DIR, Asked, DEFAULT_DIRS, DLL_LOAD_DIR, From, SEARCHES, asked};
    use proptest::prelude::*;

    proptest! {
        /// 探し方の旗は指す所になり、他の旗があれば読まない。
        #[test]
        fn search_flags_name_their_directories(flags in any::<u32>()) {
            let flags = flags & (SEARCHES | ALTERED);
            let got = asked(flags, "C:\\a\\b.dll");
            let expected = match flags {
                0 => From::Standard,
                ALTERED => From::Altered,
                _ if flags & ALTERED != 0 => From::Conflicting,
                _ => From::Flagged { dll_dir: flags & DLL_LOAD_DIR != 0, exe_dir: flags & (APPLICATION_DIR | DEFAULT_DIRS) != 0 },
            };
            prop_assert_eq!(got, Some(Asked::From(expected)));
            let relative = asked(flags, "a\\b.dll");
            let refused = flags != ALTERED && flags & (ALTERED | DLL_LOAD_DIR) != 0;
            prop_assert_eq!(relative, Some(if refused { Asked::Invalid } else { Asked::From(expected) }));
            prop_assert_eq!(asked(flags | 0x4000_0000, "C:\\a\\b.dll"), None);
        }
    }
}
