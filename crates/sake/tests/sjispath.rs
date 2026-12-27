//! 縦断シナリオ: Shift_JIS (コードページ 932) の名前のファイルとディレクトリ (`guest/sjispath.c`)。既定の ANSI
//! コードページを 932 にした sake の標準出力と終了コードが、日本語版 Windows 実機 (`guest/sjispath.ja-golden`)
//! と同じ。2 バイト目が 0x5C の文字は区切りにならず、終わりの先頭のバイトだけの文字は捨て、変換できない組は
//! U+30FB (・) の名前になり、全角の英字・ギリシャ文字・キリル文字・ローマ数字の大文字と小文字は同じ名前。
//!
//! 名前の読み方の性質: 932 の任意のバイト列の名前は、読めれば区切りを含まない部分の並びになり、各々の
//! 部分は MultiByteToWideChar(932, 0) の文字の列 (終わりの先頭のバイトを除いたもの) から作る。

#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod sjispath {
    use proptest::prelude::*;
    use sake_host_fake::Behavior;
    use sake::run::CodePage;
    use sake::win::kernel32::codepage::cp932::{Invalid, decode};
    use sake::host::HostPath;
    use sake_kernel32::fullpath::full_name;
    use sake::win::kernel32::names::NamePage;
    use sake::win::kernel32::path::{PathError, resolve};
    use sake_kernel32::path::encode_units;
    use sake::text::Wtf8;
    use sake_testkit::{SJISPATH, SJISPATH_EXIT, SJISPATH_GOLDEN};

    /// 完全な名前のバイトと、最後の部分の位置。
    fn whole(name: &[u8], page: NamePage, current: &HostPath) -> Result<Option<(Vec<u8>, Option<usize>)>, PathError> {
        Ok(full_name(name, page, current)?.map(|full| (full.bytes, full.part)))
    }

    #[test]
    fn the_japanese_host_matches_japanese_windows() {
        assert_eq!(super::scenario::matches_windows(SJISPATH, SJISPATH_GOLDEN, SJISPATH_EXIT, Behavior::default()), Ok(()));
    }

    /// 日本語版 Windows 実機で測った名前の読み方。
    #[test]
    fn shift_jis_names_decode_like_windows() {
        let parts = |name: &[u8]| resolve(name, NamePage::ansi(CodePage::Japanese), &HostPath::new(Vec::new())).map(|path| path.parts().iter().map(|part| part.as_str().map(str::to_owned)).collect::<Vec<_>>());
        // ソフト\表.txt: 2 バイト目の 0x5C (ソ 83 5C・表 95 5C) は区切りでない。
        assert_eq!(parts(b"\x83\x5c\x83\x74\x83\x67\\\x95\x5c.txt"), Ok(vec![Some("ソフト".to_owned()), Some("表.txt".to_owned())]));
        // 終わりの先頭のバイトだけの文字は捨てる。
        assert_eq!(parts(b"\x83\x5c\x83\x74\x83\x67\\\x95"), Ok(vec![Some("ソフト".to_owned())]));
        assert_eq!(parts(b"\x83"), Err(PathError::Guest(sake::win::error::WinError::PATH_NOT_FOUND)));
        // 変換できない組は ・ (U+30FB) の名前になる。
        assert_eq!(parts(b"\x81\x7f.txt"), parts(b"\x81\x45.txt"));
        assert_eq!(parts(b"\x95\x20x.txt"), parts(b"\x81\x45x.txt"));
        // 完全な名前。
        assert_eq!(whole(b"\x83\x5c\x83\x74\x83\x67\\..\\\x95\x5c.txt", NamePage::ansi(CodePage::Japanese), &HostPath::new(Vec::new())), Ok(Some((b"C:\\\x95\x5c.txt".to_vec(), Some(3)))));
        assert_eq!(whole(b"\x83\x5c\x83\x74\x83\x67\\", NamePage::ansi(CodePage::Japanese), &HostPath::new(Vec::new())), Ok(Some((b"C:\\\x83\x5c\x83\x74\x83\x67\\".to_vec(), None))));
    }

    /// 1252 の名前は MultiByteToWideChar(1252, 0) と WideCharToMultiByte(1252, 0) の表のそのままの対応 (guest/exename の
    /// `naïve_é.exe` を Windows 実機と sake の両方で同じ根の一覧に出す)。表に無い文字は最も近い文字に置き換えず拒む。
    #[test]
    fn western_names_follow_the_1252_table() {
        let root = HostPath::new(Vec::new());
        let parts = |name: &[u8]| resolve(name, NamePage::ansi(CodePage::Western), &root).map(|path| path.parts().iter().map(|part| part.as_str().map(str::to_owned)).collect::<Vec<_>>());
        assert_eq!(parts(b"na\xefve_\xe9.exe"), Ok(vec![Some("naïve_é.exe".to_owned())]));
        // 0x80 から 0x9F は表の文字 (0x95 は •)、0x5C は区切り。
        assert_eq!(parts(b"\x80\x95\\x.txt"), Ok(vec![Some("€•".to_owned()), Some("x.txt".to_owned())]));
        assert_eq!(whole(b"na\xefve_\xe9.exe", NamePage::ansi(CodePage::Western), &root), Ok(Some((b"C:\\na\xefve_\xe9.exe".to_vec(), Some(3)))));
        assert_eq!(whole(b"\x80\x95", NamePage::ansi(CodePage::Western), &root), Ok(Some((b"C:\\\x80\x95".to_vec(), Some(3)))));
        assert!(matches!(encode_units(&[0x100], CodePage::Western), Err(PathError::Unsupported(_))));
        assert_eq!(encode_units(&"naïve_é".encode_utf16().collect::<Vec<u16>>(), CodePage::Western), Ok(b"na\xefve_\xe9".to_vec()));
        // 対になっていないサロゲートはどのコードページにも無い。
        assert!(matches!(encode_units(&[0x61, 0xD800], CodePage::Western), Err(PathError::Unsupported(_))));
        assert!(matches!(encode_units(&[0x61, 0xDC00], CodePage::Japanese), Err(PathError::Unsupported(_))));
    }

    /// 日本語版 Windows 実機が同じ名前と見なした組 (guest/sjispath.ja-golden の case.* と open.large_a)。
    #[test]
    fn measured_cases_fold_together() {
        for (small, large) in [("ａ.txt", "Ａ.txt"), ("α.txt", "Α.txt"), ("а.txt", "А.txt"), ("ⅰ.txt", "Ⅰ.txt"), ("abc", "ABC")] {
            assert_eq!(HostPath::new(vec![Wtf8::from(small)]).folded(), HostPath::new(vec![Wtf8::from(large)]).folded(), "{small} {large}");
        }
        // 平仮名と片仮名は大文字と小文字ではない。
        assert_ne!(HostPath::new(vec![Wtf8::from("あ")]).folded(), HostPath::new(vec![Wtf8::from("ア")]).folded());
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

        /// 任意のバイト列の名前は、読めれば区切りを含まない部分の並びで、部分を繋ぐと MultiByteToWideChar の
        /// 文字の列の、区切りを除いた (`.` と `..` を畳む前の) 部分の一つ一つになる。
        #[test]
        fn any_shift_jis_name_is_plain_parts_or_refused(name in proptest::collection::vec(any::<u8>(), 1..24)) {
            if let Ok(path) = resolve(&name, NamePage::ansi(CodePage::Japanese), &HostPath::new(Vec::new())) {
                let units = decode(&name, Invalid::Replace).unwrap_or_default();
                for part in path.parts() {
                    let part = part.to_units();
                    prop_assert!(!part.is_empty() && !part.contains(&0x5C) && !part.contains(&0x2F));
                    prop_assert!(units.windows(part.len()).any(|window| window == part.as_slice()), "{:02x?} → {:?}", name, path.parts());
                }
            }
        }
    }
}
