//! Win32 のファイル名の解釈 (`win::path::resolve`): 受け付けた名前は C: の根からの素直な部分の並びに
//! なり、`.` と `..` を手で畳んだ模型と同じになる。使えない文字はゲストへ INVALID_NAME を返し、空の
//! 名前は PATH_NOT_FOUND を返す。

#[cfg(test)]
mod path {
    use proptest::prelude::*;
    use sake::win::error::WinError;
    use sake::run::CodePage;
    use sake::win::path::{PathError, resolve};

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
        fn names_fold_dots_like_the_model(pieces in prop::collection::vec(piece(), 1..8), slashes in prop::collection::vec(any::<bool>(), 8), drive in any::<bool>()) {
            let mut text = String::from(if drive { "C:\\" } else { "" });
            let mut model: Vec<String> = Vec::new();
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
            let resolved = resolve(text.as_bytes(), CodePage::Western);
            prop_assert_eq!(resolved.as_ref().map(|path| path.parts().to_vec()), Ok(model), "{}", text);
        }

        #[test]
        fn any_name_is_plain_parts_or_refused(name in prop::collection::vec(any::<u8>(), 0..40)) {
            match resolve(&name, CodePage::Western) {
                Ok(path) => {
                    for part in path.parts() {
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
        assert_eq!(resolve(b"", CodePage::Western).map(|path| path.parts().to_vec()), Err(PathError::Guest(WinError::PATH_NOT_FOUND)));
        assert_eq!(resolve(b"a<b", CodePage::Western).map(|path| path.parts().to_vec()), Err(PathError::Guest(WinError::INVALID_NAME)));
        for name in [&b"\\\\server\\share"[..], b"D:\\a", b"C:a", b"a:b", b"a.", b"a ", b"CON", b"com1.txt", b"\xE3\x81\x82"] {
            assert!(matches!(resolve(name, CodePage::Western), Err(PathError::Unsupported(_))), "{name:?}");
        }
    }
}
