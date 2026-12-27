use proptest::prelude::*;

use super::{Seen, Why, walk};

/// `a` はディレクトリ、`f` はファイル (下の名前は聞けない)、`l` は `/a` へのリンク、`s` は自分へのリンクで、他は無い。名前は大文字と小文字を区別しない。
fn look(path: &[u8]) -> Result<Seen, ()> {
    if path.windows(3).any(|part| part.eq_ignore_ascii_case(b"/f/")) {
        return Err(());
    }
    let name = path.rsplit(|byte| *byte == b'/').next().unwrap_or_default().to_ascii_lowercase();
    match name.as_slice() {
        b"a" | b"f" => Ok(Seen::Entry(name)),
        b"l" => Ok(Seen::Link(b"/a".to_vec())),
        b"s" => Ok(Seen::Link(b"s".to_vec())),
        _ => Err(()),
    }
}

proptest! {
    /// 着いた道は平らで、もう一度たどっても変わらない。失敗は理由を一つ持つ。
    #[test]
    fn walking_ends_on_a_plain_path(path in "[aAflsx./]{0,24}") {
        match walk(path.as_bytes(), b"/", look) {
            Ok(done) => {
                prop_assert!(done.starts_with(b"/"));
                prop_assert!(done == b"/" || done.split(|byte| *byte == b'/').skip(1).all(|part| !matches!(part, b"" | b"." | b"..")));
                let again = walk(&done, b"/", look);
                prop_assert_eq!(again, Ok(done));
            }
            Err(astray) => prop_assert_eq!(astray.why == Why::Empty, path.is_empty()),
        }
    }
}
