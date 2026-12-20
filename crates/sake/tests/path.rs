//! Win32 のファイル名の解釈 (`win::kernel32::path::resolve`): 受け付けた名前は C: の根からの素直な部分の並びに
//! なり、`.` と `..` を手で畳んだ模型と同じになる。区切りか `C:\` で始まる名前は根から、他 (`C:名前` を
//! 含む) は現在のディレクトリから読む。使えない文字はゲストへ INVALID_NAME を返し、空の
//! 名前は PATH_NOT_FOUND を返す。

#[cfg(test)]
mod path {
    use proptest::prelude::*;
    use sake::win::error::WinError;
    use sake::run::CodePage;
    use sake::host::HostPath;
    use sake::win::kernel32::path::{PathError, Search, matches, ntfs_order, resolve, search};

    /// 根 (`C:\`)。
    fn root() -> HostPath {
        HostPath::new(Vec::new())
    }

    /// 名前の始まりの形。
    #[derive(Clone, Copy, Debug)]
    enum Start {
        /// 現在のディレクトリからの相対名。
        Relative,
        /// `\` で始まる、根からの名前。
        Rooted,
        /// `C:\` で始まる絶対名。
        Absolute,
        /// `C:` に続く、現在のディレクトリからの名前。
        Drive,
    }

    fn start() -> impl Strategy<Value = Start> {
        prop_oneof![Just(Start::Relative), Just(Start::Rooted), Just(Start::Absolute), Just(Start::Drive)]
    }

    /// 名前に使える部分 (デバイスの名前にも、点や空白で終わる名前にもならない)。
    fn plain_part() -> impl Strategy<Value = String> {
        "[a-z][a-z0-9_]{0,6}(\\.[a-z0-9]{1,3})?".prop_filter("デバイスの名前", |part| {
            let stem = part.split('.').next().unwrap_or(part);
            !["con", "prn", "aux", "nul"].contains(&stem) && !(stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")))
        })
    }

    /// 名前の一つの部分: 素直な名前、`.`、`..`、空 (区切りの重なり)。
    #[derive(Clone, Debug)]
    enum Piece {
        Plain(String),
        Here,
        Up,
        Empty,
    }

    fn piece() -> impl Strategy<Value = Piece> {
        prop_oneof![
            4 => plain_part().prop_map(Piece::Plain),
            1 => Just(Piece::Here),
            1 => Just(Piece::Up),
            1 => Just(Piece::Empty),
        ]
    }

    proptest! {
        #[test]
        fn names_fold_dots_like_the_model(pieces in prop::collection::vec(piece(), 1..8), slashes in prop::collection::vec(any::<bool>(), 8), start in start(), current in prop::collection::vec(plain_part(), 0..3)) {
            let (mut text, mut model) = match start {
                Start::Relative => (String::new(), current.clone()),
                Start::Rooted => (String::from("\\"), Vec::new()),
                Start::Absolute => (String::from("C:\\"), Vec::new()),
                Start::Drive => (String::from("C:"), current.clone()),
            };
            for (index, piece) in pieces.iter().enumerate() {
                if index > 0 {
                    text.push(if slashes.get(index).copied().unwrap_or(false) { '/' } else { '\\' });
                }
                match piece {
                    Piece::Plain(part) => {
                        text.push_str(part);
                        model.push(part.clone());
                    }
                    Piece::Here => text.push('.'),
                    Piece::Up => {
                        text.push_str("..");
                        model.pop();
                    }
                    Piece::Empty => {}
                }
            }
            // 先頭の区切りが二つ重なると UNC になるので、その形は別に確かめる。
            prop_assume!(!(text.starts_with(['\\', '/']) && text.chars().nth(1).is_some_and(|c| c == '\\' || c == '/')));
            prop_assume!(!text.is_empty());
            // 相対名の始まりが区切りになると根からの名前になるので、その形は Rooted が確かめる。
            let prefix = match start {
                Start::Relative => 0,
                Start::Drive => 2,
                Start::Rooted | Start::Absolute => text.len(),
            };
            prop_assume!(!text.get(prefix..).unwrap_or_default().starts_with(['\\', '/']));
            let resolved = resolve(text.as_bytes(), CodePage::Western, &HostPath::new(current));
            prop_assert_eq!(resolved.as_ref().map(|path| path.parts().to_vec()), Ok(model), "{}", text);
        }

        #[test]
        fn any_name_is_plain_parts_or_refused(name in prop::collection::vec(any::<u8>(), 0..40)) {
            match resolve(&name, CodePage::Western, &root()) {
                Ok(path) => {
                    for part in path.parts() {
                        prop_assert!(!part.is_empty() && part != "." && part != "..");
                        prop_assert!(!part.contains(['\\', '/']));
                        // コロンは NTFS のストリームとして通るが、退化した形 (一つで端につく・二つ以上) は拒む
                        // (colonprobe プローブ — 実機は INVALID_NAME・PATH_NOT_FOUND)。
                        let colons = part.bytes().filter(|byte| *byte == b':').count();
                        prop_assert!(colons == 0 || (colons == 1 && !part.starts_with(':') && !part.ends_with(':')));
                        prop_assert!(!part.bytes().any(|byte| byte < 0x20 || b"<>\"|?*".contains(&byte)));
                        prop_assert!(!part.ends_with(['.', ' ']));
                    }
                }
                Err(PathError::Guest(error)) => {
                    prop_assert!(error == WinError::INVALID_NAME || error == WinError::PATH_NOT_FOUND);
                }
                Err(PathError::Unsupported(_)) => {}
            }
        }
    }

    #[test]
    fn refused_forms_are_refused() {
        assert_eq!(resolve(b"", CodePage::Western, &root()).map(|path| path.parts().to_vec()), Err(PathError::Guest(WinError::PATH_NOT_FOUND)));
        assert_eq!(resolve(b"a<b", CodePage::Western, &root()).map(|path| path.parts().to_vec()), Err(PathError::Guest(WinError::INVALID_NAME)));
        for name in [&b"\\\\server\\share"[..], b"D:\\a", b"a.", b"a ", b"\xE3\x81\x82"] {
            assert!(matches!(resolve(name, CodePage::Western, &root()), Err(PathError::Unsupported(_))), "{name:?}");
        }
        // ストリームとデバイスの名前は解釈を通る (実機は開ける — membad プローブの cf.stream/nul)。
        // デバイスは create_file が横取りし、拡張子つき (com1.txt) は普通のファイル。
        for name in [&b"ff.txt:str"[..], &b"ab:c"[..], b"CON", b"com1.txt"] {
            assert!(resolve(name, CodePage::Western, &root()).is_ok(), "{name:?}");
        }
        // コロンの退化した形 (colonprobe プローブ): 一つで端なら INVALID_NAME、二つ以上なら PATH_NOT_FOUND。
        for name in [&b":"[..], &b":a"[..], &b"ab:"[..]] {
            assert!(matches!(resolve(name, CodePage::Western, &root()), Err(PathError::Guest(WinError::INVALID_NAME))), "{name:?}");
        }
        for name in [&b"::"[..], &b"ab:c:d"[..]] {
            assert!(matches!(resolve(name, CodePage::Western, &root()), Err(PathError::Guest(WinError::PATH_NOT_FOUND))), "{name:?}");
        }
    }

    /// guest/findfile.golden の型紙と名前 (Windows 実機の答え)。
    const MEASURED: [(&str, &[&str]); 5] = [
        ("*", &[".", "..", "Alpha.txt", "beta.TXT", "gamma.dat", "LongFileName.text", "sub"]),
        ("*.txt", &["Alpha.txt", "beta.TXT"]),
        ("?????.txt", &["Alpha.txt", "beta.TXT"]),
        ("*.*", &[".", "..", "Alpha.txt", "beta.TXT", "gamma.dat", "LongFileName.text", "sub"]),
        ("*.zzz", &[]),
    ];

    #[test]
    fn dos_wildcards_match_like_windows() {
        let names = [".", "..", "Alpha.txt", "beta.TXT", "gamma.dat", "LongFileName.text", "sub"];
        for (pattern, expected) in MEASURED {
            let found: Vec<&str> = names.iter().copied().filter(|name| matches(pattern, name)).collect();
            assert_eq!(found, expected, "{pattern}");
        }
        assert!(matches("ALPHA.TXT", "Alpha.txt"));
        assert!(!matches("Alpha.txt", "Alpha.txt2"));
        let mut sorted = ["sub", "LongFileName.text", "gamma.dat", "beta.TXT", "Alpha.txt"];
        sorted.sort_by_key(|name| ntfs_order(name));
        assert_eq!(sorted, ["Alpha.txt", "beta.TXT", "gamma.dat", "LongFileName.text", "sub"]);
        // NTFS は大文字の表で比べるので、`_` (0x5F) は英字 (大文字 0x41-0x5A) の後。
        assert!(ntfs_order("_a") > ntfs_order("Z"));
    }

    #[test]
    fn search_names_split_like_windows() {
        let current = HostPath::new(vec!["work".to_owned()]);
        let split = |name: &str| search(name.as_bytes(), CodePage::Western, &current);
        assert_eq!(split(""), Err(PathError::Guest(WinError::PATH_NOT_FOUND)));
        assert_eq!(split("ffdir\\"), Err(PathError::Guest(WinError::INVALID_PARAMETER)));
        let found = split("ffdir\\*.txt");
        assert_eq!(found, Ok(Search { dir: HostPath::new(vec!["work".to_owned(), "ffdir".to_owned()]), pattern: "*.txt".to_owned() }));
        assert_eq!(split("C:\\krkr.cf"), Ok(Search { dir: root(), pattern: "krkr.cf".to_owned() }));
        assert_eq!(split("x.txt"), Ok(Search { dir: current.clone(), pattern: "x.txt".to_owned() }));
    }

    proptest! {
        #[test]
        fn a_plain_name_matches_itself_in_any_case(name in plain_part(), flips in prop::collection::vec(any::<bool>(), 12)) {
            let changed: String = name.chars().zip(flips.iter().cycle()).map(|(c, flip)| if *flip { c.to_ascii_uppercase() } else { c }).collect();
            prop_assert!(matches(&name, &changed));
            prop_assert!(matches("*", &changed));
        }
    }
}
