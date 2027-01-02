use proptest::prelude::*;

use super::{inside, shown, split_file, with_extension};
use sake_host::HostPath;
use sake_text::Wtf8;

#[test]
fn bare_names_get_the_extension() {
    assert_eq!(with_extension("C:\\dir.x\\a"), "C:\\dir.x\\a.DLL");
    assert_eq!(with_extension("C:\\dir\\a."), "C:\\dir\\a");
    assert_eq!(with_extension("a.bin"), "a.bin");
}

proptest! {
    /// 分けたファイルをディレクトリへ戻すと、拡張子を補った元の道筋になる。見える名前は部分をつないだもの。
    #[test]
    fn a_split_path_joins_back(dirs in proptest::collection::vec("[a-z]{1,4}", 0..4), stem in "[a-zA-Z]{1,6}", extended: bool) {
        let file = if extended { format!("{stem}.ocx") } else { stem.clone() };
        let dir = HostPath::new(dirs.iter().map(|part| Wtf8::from(part.as_str())).collect());
        let (found, name) = split_file(&inside(&dir, &file)).ok_or_else(|| TestCaseError::fail("分けられない"))?;
        prop_assert_eq!(&found, &dir);
        prop_assert_eq!(&name, &if extended { file } else { format!("{stem}.DLL") });
        prop_assert_eq!(&with_extension(&name), &name);
        let whole: Vec<&str> = dirs.iter().map(String::as_str).chain([name.as_str()]).collect();
        prop_assert_eq!(shown(&inside(&dir, &name)), Some(format!("C:\\{}", whole.join("\\"))));
        prop_assert_eq!(shown(&inside(&dir, "ａ")), None);
        prop_assert_eq!(split_file(&HostPath::new(Vec::new())), None);
    }
}
