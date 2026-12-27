//! Win32 のファイル名の解釈 (`win::kernel32::path::resolve`): 受け付けた名前は C: の根からの素直な部分の並びに
//! なり、`.` と `..` を手で畳んだ模型と同じになる。区切りか `C:\` で始まる名前は根から、他 (`C:名前` を
//! 含む) は現在のディレクトリから読む。使えない文字はゲストへ INVALID_NAME を返し、空の
//! 名前は PATH_NOT_FOUND を返す。

#[cfg(test)]
mod path {
    use proptest::prelude::*;
    use sake::win::cases::Kernel32Case;
    use sake::win::error::WinError;
    use sake::run::CodePage;
    use sake::host::HostPath;
    use sake::win::kernel32::names::NamePage;
    use sake_kernel32::fullpath::full_units;
    use sake::win::kernel32::path::{PathError, matches, resolve};
    use sake_kernel32::path::{Search, ntfs_order, resolve_wide, search};
    use sake::text::{Wide, Wtf8};

    /// 道筋の部分の文字列 (試験の名前は対になっていないサロゲートを含まない)。
    fn strings(path: &HostPath) -> Vec<String> {
        path.parts().iter().map(|part| part.as_str().unwrap().to_owned()).collect()
    }

    /// 文字列の部分の道筋。
    fn path_of(parts: &[String]) -> HostPath {
        HostPath::new(parts.iter().map(|part| Wtf8::from(part.as_str())).collect())
    }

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
        /// 素直な部分の名前は、`\\?\` を付けても同じ道筋になる。正規化で変わる部分があれば断る。
        #[test]
        fn a_verbatim_name_is_the_plain_name(parts in prop::collection::vec(plain_part(), 0..4), trailing in any::<bool>(), odd in prop_oneof![Just("."), Just(".."), Just("a."), Just("a "), Just("nul"), Just("a/b"), Just("")]) {
            let tail = if trailing && !parts.is_empty() { "\\" } else { "" };
            let plain = format!("C:\\{}{tail}", parts.join("\\"));
            let wide = |name: &str| Wide::new(name.encode_utf16().collect());
            prop_assert_eq!(resolve_wide(&wide(&format!("\\\\?\\{plain}")), &root()), Ok(path_of(&parts)));
            let changed = format!("\\\\?\\C:\\x\\{odd}\\y");
            prop_assert_eq!(resolve_wide(&wide(&changed), &root()), Err(PathError::Unsupported(Kernel32Case::UncOrDeviceNamespace)));
        }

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
            let resolved = resolve(text.as_bytes(), NamePage::ansi(CodePage::Western), &path_of(&current));
            prop_assert_eq!(resolved.as_ref().map(strings), Ok(model), "{}", text);
        }

        #[test]
        fn any_name_is_plain_parts_or_refused(name in prop::collection::vec(any::<u8>(), 0..40)) {
            match resolve(&name, NamePage::ansi(CodePage::Western), &root()) {
                Ok(path) => {
                    for part in strings(&path) {
                        let part = part.as_str();
                        prop_assert!(!part.is_empty() && part != "." && part != "..");
                        prop_assert!(!part.contains(['\\', '/', ':']));
                        prop_assert!(!part.bytes().any(|byte| byte < 0x20 || b"<>\"|?*".contains(&byte)));
                        prop_assert!(!part.ends_with(['.', ' ']));
                    }
                }
                Err(PathError::Guest(error)) => {
                    prop_assert!(error == WinError::INVALID_NAME || (error == WinError::PATH_NOT_FOUND && name.is_empty()));
                }
                Err(PathError::Unsupported(_)) => {}
            }
        }
    }

    #[test]
    fn refused_forms_are_refused() {
        assert_eq!(resolve(b"", NamePage::ansi(CodePage::Western), &root()).map(|path| strings(&path)), Err(PathError::Guest(WinError::PATH_NOT_FOUND)));
        assert_eq!(resolve(b"a<b", NamePage::ansi(CodePage::Western), &root()).map(|path| strings(&path)), Err(PathError::Guest(WinError::INVALID_NAME)));
        for name in [&b"\\\\server\\share"[..], b"D:\\a", b"a:b", b"a.\\b", b"a \\b", b"...", b"CON", b"com1.txt"] {
            assert!(matches!(resolve(name, NamePage::ansi(CodePage::Western), &root()), Err(PathError::Unsupported(_))), "{name:?}");
        }
        // 終わりの部分の点と空白は、名前に入らない (guest/fullname.golden)。
        for name in [&b"a."[..], b"a ", b"a. ."] {
            assert_eq!(resolve(name, NamePage::ansi(CodePage::Western), &root()).map(|path| strings(&path)), Ok(vec!["a".to_owned()]));
        }
        // 1252 の ASCII でないバイトは表の文字の名前 (0x81 は文字の無いバイトで U+0081)。
        assert_eq!(resolve(b"\xE3\x81\x82", NamePage::ansi(CodePage::Western), &root()).map(|path| strings(&path)), Ok(vec!["ã\u{81}‚".to_owned()]));
    }

    /// W 版の名前は UTF-16 の単位の並びのまま読む: 対になっていないサロゲートは名前の一部で、区切り・点・空白の
    /// 決まりは A 版と同じ (guest/lonename.golden)。対になったサロゲートは一つの文字のまま。
    #[test]
    fn wide_names_keep_lone_surrogates() {
        let wide = |units: &[u16]| resolve_wide(&Wide::new(units.to_vec()), &root());
        let lone = Wtf8::from_units(&[0x61, 0xD800, 0x2E, 0x74]);
        assert_eq!(wide(&[0x5C, 0x64, 0xDC00, 0x5C, 0x61, 0xD800, 0x2E, 0x74]), Ok(HostPath::new(vec![Wtf8::from_units(&[0x64, 0xDC00]), lone.clone()])));
        assert_eq!(wide(&[0x61, 0xD800, 0x2E, 0x74]).map(|path| path.parts()[0].to_units()), Ok(vec![0x61, 0xD800, 0x2E, 0x74]));
        assert_eq!(wide(&[0xD83D, 0xDE00]).map(|path| path.parts()[0].as_str().map(str::to_owned)), Ok(Some("😀".to_owned())));
        assert_eq!(wide(&[]), Err(PathError::Guest(WinError::PATH_NOT_FOUND)));
        assert_eq!(wide(&[0xD800, 0x3C]), Err(PathError::Guest(WinError::INVALID_NAME)));
        assert_eq!(wide(&[0xD800, 0x2E]).map(|path| path.parts()[0].to_units()), Ok(vec![0xD800]));
        assert!(matches!(wide(&[0x5C, 0x5C, 0xD800]), Err(PathError::Unsupported(_))));
    }

    proptest! {
        /// どの単位の並びの名前も、受け付けた部分は、終わりの点を除いた元の単位を区切りで分けたもの (サロゲートを分けない・変えない)。
        #[test]
        fn wide_parts_are_the_units_between_separators(units in prop::collection::vec(prop_oneof![Just(0x5Cu16), Just(0x61u16), Just(0x2Eu16), 0xD800u16..=0xDFFF, 0x80u16..0x3000], 1..16)) {
            if let Ok(path) = resolve_wide(&Wide::new(units.clone()), &root()) {
                let mut units = units;
                let full = units.clone();
                while units.last() == Some(&0x2E) {
                    units.pop();
                }
                if matches!(units.last(), None | Some(&0x5C)) {
                    units = full;
                }
                let pieces: Vec<Vec<u16>> = units.split(|unit| *unit == 0x5C).filter(|piece| !piece.is_empty() && *piece != [0x2E]).map(<[u16]>::to_vec).collect();
                prop_assume!(!pieces.iter().any(|piece| piece == &[0x2E, 0x2E]));
                prop_assert_eq!(path.parts().iter().map(Wtf8::to_units).collect::<Vec<_>>(), pieces);
            }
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
            let found: Vec<&str> = names.iter().copied().filter(|name| matches(&Wtf8::from(pattern), &Wtf8::from(*name))).collect();
            assert_eq!(found, expected, "{pattern}");
        }
        assert!(matches(&Wtf8::from("ALPHA.TXT"), &Wtf8::from("Alpha.txt")));
        assert!(!matches(&Wtf8::from("Alpha.txt"), &Wtf8::from("Alpha.txt2")));
        let mut sorted = ["sub", "LongFileName.text", "gamma.dat", "beta.TXT", "Alpha.txt"];
        sorted.sort_by_key(|name| ntfs_order(&Wtf8::from(*name)));
        assert_eq!(sorted, ["Alpha.txt", "beta.TXT", "gamma.dat", "LongFileName.text", "sub"]);
        // NTFS は大文字の表で比べるので、`_` (0x5F) は英字 (大文字 0x41-0x5A) の後。
        assert!(ntfs_order(&Wtf8::from("_a")) > ntfs_order(&Wtf8::from("Z")));
        // 対になっていないサロゲートは一つの符号点として `?` に合い、大文字の表で写されない (guest/lonename.golden)。
        let lone = Wtf8::from_units(&[0x61, 0xD800, 0x62]);
        assert!(matches(&Wtf8::from("a?b"), &lone));
        assert!(matches(&Wtf8::from("A*"), &lone));
        assert!(!matches(&Wtf8::from_units(&[0x61, 0xDC00, 0x62]), &lone));
        assert_eq!(ntfs_order(&lone), [0x41, 0xD800, 0x42]);
    }

    /// 長さは `.` と `..` を畳む前に、現在のディレクトリとつないで数える (guest/attrlong.golden)。
    #[test]
    fn names_over_max_path_are_counted_before_folding() {
        let windows = HostPath::new(vec![Wtf8::from("Windows")]);
        let long = |head: &str, count: usize| resolve(format!("{head}{}", "a".repeat(count)).as_bytes(), NamePage::ansi(CodePage::Western), &windows).map(|path| strings(&path).len());
        let over = Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath));
        let invalid = Err(PathError::Guest(WinError::INVALID_NAME));
        let rows = [("", 248, Ok(2)), ("", 249, over), ("C:", 248, Ok(2)), ("C:", 249, over), ("..\\", 245, Ok(1)), ("..\\", 246, over), ("C:\\", 255, Ok(1)), ("C:\\", 256, invalid), ("\\", 257, over)];
        for (head, count, want) in rows {
            assert_eq!(long(head, count), want, "{head} {count}");
        }
        let found = |head: &str, count: usize, tail: &str| search(format!("{head}{}{tail}", "a".repeat(count)).as_bytes(), NamePage::ansi(CodePage::Western), &windows).map(|_| ());
        assert_eq!(found("", 249, ""), Err(PathError::Guest(WinError::PATH_NOT_FOUND)));
        assert_eq!(found("C:\\", 256, ""), Err(PathError::Guest(WinError::INVALID_PARAMETER)));
        assert_eq!(found("", 247, "\\"), Err(PathError::Guest(WinError::INVALID_PARAMETER)));
        assert_eq!(found("\\", 255, "\\"), over.map(|_: usize| ()));
    }

    #[test]
    fn search_names_split_like_windows() {
        let current = HostPath::new(vec![Wtf8::from("work")]);
        let split = |name: &str| search(name.as_bytes(), NamePage::ansi(CodePage::Western), &current);
        assert_eq!(split(""), Err(PathError::Guest(WinError::PATH_NOT_FOUND)));
        assert_eq!(split("ffdir\\"), Err(PathError::Guest(WinError::INVALID_PARAMETER)));
        let found = split("ffdir\\*.txt");
        assert_eq!(found, Ok(Search { dir: HostPath::new(vec![Wtf8::from("work"), Wtf8::from("ffdir")]), pattern: Wtf8::from("*.txt") }));
        assert_eq!(split("C:\\krkr.cf"), Ok(Search { dir: root(), pattern: Wtf8::from("krkr.cf") }));
        assert_eq!(split("x.txt"), Ok(Search { dir: current.clone(), pattern: Wtf8::from("x.txt") }));
        for (name, dir, pattern) in [(".", root(), "work"), ("a\\b\\..", current.clone(), "a")] {
            assert_eq!(split(name), Ok(Search { dir, pattern: Wtf8::from(pattern) }), "{name}");
        }
        assert_eq!(split(".."), Err(PathError::Guest(WinError::FILE_NOT_FOUND)));
    }

    proptest! {
        /// GetFullPathName の畳み方は、ファイルを開くときの畳み方と同じ部分の並びになり、畳んだ名前をもう一度畳んでも
        /// 変わらない。
        #[test]
        fn a_full_name_folds_dots_like_opening_and_is_stable(pieces in prop::collection::vec(piece(), 1..8), current in prop::collection::vec(plain_part(), 0..3)) {
            let mut model = current.clone();
            let mut texts = Vec::new();
            for piece in &pieces {
                match piece {
                    Piece::Plain(part) => {
                        texts.push(part.clone());
                        model.push(part.clone());
                    }
                    Piece::Here => texts.push(String::from(".")),
                    Piece::Up => {
                        texts.push(String::from(".."));
                        model.pop();
                    }
                    Piece::Empty => texts.push(String::new()),
                }
            }
            let text = texts.join("\\");
            prop_assume!(!text.is_empty() && !text.starts_with('\\'));
            let ends_with_separator = text.ends_with('\\');
            let here = path_of(&current);
            let full = full_units(&text.encode_utf16().collect::<Vec<_>>(), &here).unwrap();
            let mut expected = format!("C:\\{}", model.join("\\"));
            if ends_with_separator && !model.is_empty() {
                expected.push('\\');
            }
            prop_assert_eq!(&full.bytes, &expected.encode_utf16().collect::<Vec<_>>(), "{}", text);
            let again = full_units(&full.bytes, &here).unwrap();
            prop_assert_eq!(&again.bytes, &full.bytes);
        }
    }

    proptest! {
        #[test]
        fn a_plain_name_matches_itself_in_any_case(name in plain_part(), flips in prop::collection::vec(any::<bool>(), 12)) {
            let changed: String = name.chars().zip(flips.iter().cycle()).map(|(c, flip)| if *flip { c.to_ascii_uppercase() } else { c }).collect();
            prop_assert!(matches(&Wtf8::from(name.as_str()), &Wtf8::from(changed.as_str())));
            prop_assert!(matches(&Wtf8::from("*"), &Wtf8::from(changed.as_str())));
        }
    }
}
