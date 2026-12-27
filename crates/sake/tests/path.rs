//! kernel32 の、名前を取る関数の下ごしらえ: W 版の名前の読み方、検索の名前の分け方、完全な名前の畳み方。名前の解釈そのもの
//! (`resolve`) の性質は sake-winfiles の path の試験にある。

#[cfg(test)]
mod path {
    use proptest::prelude::*;
    use sake::host::HostPath;
    use sake::run::CodePage;
    use sake::text::{Wide, Wtf8};
    use sake::win::cases::Kernel32Case;
    use sake::win::error::WinError;
    use sake::win::kernel32::names::NamePage;
    use sake::win::kernel32::path::{PathError, resolve_units};
    use sake_kernel32::fullpath::full_units;
    use sake_kernel32::path::{Search, ntfs_order, resolve_wide, search};

    /// 根 (`C:\`)。
    fn root() -> HostPath {
        HostPath::new(Vec::new())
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

    #[test]
    fn names_are_sorted_like_ntfs() {
        let mut sorted = ["sub", "LongFileName.text", "gamma.dat", "beta.TXT", "Alpha.txt"];
        sorted.sort_by_key(|name| ntfs_order(&Wtf8::from(*name)));
        assert_eq!(sorted, ["Alpha.txt", "beta.TXT", "gamma.dat", "LongFileName.text", "sub"]);
        // NTFS は大文字の表で比べるので、`_` (0x5F) は英字 (大文字 0x41-0x5A) の後。
        assert!(ntfs_order(&Wtf8::from("_a")) > ntfs_order(&Wtf8::from("Z")));
        // 対になっていないサロゲートは大文字の表で写されない (guest/lonename.golden)。
        assert_eq!(ntfs_order(&Wtf8::from_units(&[0x61, 0xD800, 0x62])), [0x41, 0xD800, 0x42]);
    }

    /// 検索の名前の長さも、現在のディレクトリとつないで数える。
    #[test]
    fn long_search_names_are_refused() {
        let windows = HostPath::new(vec![Wtf8::from("Windows")]);
        let found = |head: &str, count: usize, tail: &str| search(format!("{head}{}{tail}", "a".repeat(count)).as_bytes(), NamePage::ansi(CodePage::Western), &windows).map(|_| ());
        assert_eq!(found("", 249, ""), Err(PathError::Guest(WinError::PATH_NOT_FOUND)));
        assert_eq!(found("C:\\", 256, ""), Err(PathError::Guest(WinError::INVALID_PARAMETER)));
        assert_eq!(found("", 247, "\\"), Err(PathError::Guest(WinError::INVALID_PARAMETER)));
        assert_eq!(found("\\", 255, "\\"), Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath)));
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
        fn a_full_name_folds_dots_like_opening_and_is_stable(text in r"([a-m]{1,4}|\.|\.\.)(\\([a-m]{1,4}|\.|\.\.|)){0,7}", current in prop::collection::vec("[a-m]{1,4}", 0..3)) {
            let units: Vec<u16> = text.encode_utf16().collect();
            let here = HostPath::new(current.iter().map(|part| Wtf8::from(part.as_str())).collect());
            let opened = resolve_units(&units, &here).unwrap();
            let full = full_units(&units, &here).unwrap();
            let mut expected = format!("C:\\{}", opened.parts().iter().map(|part| part.as_str().unwrap()).collect::<Vec<_>>().join("\\"));
            if text.ends_with('\\') && !opened.parts().is_empty() {
                expected.push('\\');
            }
            prop_assert_eq!(&full.bytes, &expected.encode_utf16().collect::<Vec<_>>(), "{}", text);
            let again = full_units(&full.bytes, &here).unwrap();
            prop_assert_eq!(&again.bytes, &full.bytes);
        }
    }
}
