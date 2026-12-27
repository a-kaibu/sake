//! 一つのソースの行数の上限。
//!
//! 新しいファイルと、上限までに収まっていたファイルは [`MOST`] 行まで。もう超えているファイルは、変える前の行数まで: 減らすことはできて、
//! 増やすことはできない。上限の台帳は持たず、変える前のコミットの同じファイルを上限にするので、別々の PR が一つの表で衝突しない。

use std::collections::BTreeMap;

use crate::change::Change;
use crate::repo::ends;

/// 一つのソースの行数の上限。
pub const MOST: usize = 300;

/// 上限を見るファイル。
const KINDS: [&str; 2] = ["rs", "mjs"];

/// `old` を動かしたものが `new` か: `new` の行の半分より多くが `old` にある (空の行は数えない)。
fn moved(old: &str, new: &str) -> bool {
    let mut left: BTreeMap<&str, usize> = BTreeMap::new();
    for line in old.lines() {
        let count = left.entry(line).or_default();
        *count = count.saturating_add(1);
    }
    let (mut kept, mut all) = (0_usize, 0_usize);
    for line in new.lines().filter(|line| !line.trim().is_empty()) {
        all = all.saturating_add(1);
        if let Some(count) = left.get_mut(line).filter(|count| **count > 0) {
            *count = count.saturating_sub(1);
            kept = kept.saturating_add(1);
        }
    }
    kept > all / 2
}

/// 上限を超えたファイルと、その行数と、上限。別の道へ動かしただけのファイルは、この変更で消えた元のファイルの行数を上限にする。
#[must_use]
pub fn over(change: &Change) -> Vec<(&str, usize, usize)> {
    let gone: Vec<&str> = change.files.iter().filter(|file| file.new.is_none() && ends(&file.path, &KINDS)).filter_map(|file| file.old.as_deref()).collect();
    let checked = change.files.iter().filter(|file| ends(&file.path, &KINDS)).filter_map(|file| Some((file, file.new.as_deref()?)));
    checked
        .filter_map(|(file, new)| {
            let lines = new.lines().count();
            if lines <= MOST {
                return None;
            }
            let before = match file.old.as_deref() {
                Some(old) => old.lines().count(),
                None => gone.iter().filter(|old| moved(old, new)).map(|old| old.lines().count()).max().unwrap_or(0),
            };
            let most = before.max(MOST);
            (lines > most).then_some((file.path.as_str(), lines, most))
        })
        .collect()
}

/// この変更のどのソースも、行数の上限に収まること。
///
/// # Errors
///
/// 上限を超えたファイルがある。
pub fn within(change: &Change) -> Result<(), String> {
    let rows: Vec<String> = over(change).into_iter().map(|(path, lines, most)| format!("  {path}: {lines} 行 (上限 {most})")).collect();
    if rows.is_empty() { Ok(()) } else { Err(format!("一つのソースは {MOST} 行まで、もう超えているものは今の行数まで。役割ごとのモジュールに分ける (docs/conventions.md):\n{}", rows.join("\n"))) }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::change::File;

    /// `count` 行のソース。`tag` が違えば、どの行も違う。
    fn text(tag: &str, count: usize) -> String {
        (0..count).map(|at| format!("{tag}{at};\n")).collect::<Vec<_>>().concat()
    }

    fn file(path: &str, old: Option<String>, new: Option<String>) -> File {
        File { path: path.to_owned(), old, new, hunks: Vec::new() }
    }

    fn found(files: Vec<File>) -> Vec<(String, usize, usize)> {
        over(&Change { files }).into_iter().map(|(path, lines, most)| (path.to_owned(), lines, most)).collect()
    }

    #[test]
    fn a_new_file_over_the_limit_fails() {
        assert_eq!(found(vec![file("crates/a/src/a.rs", None, Some(text("a", 301)))]), [("crates/a/src/a.rs".to_owned(), 301, 300)]);
        assert_eq!(found(vec![file("crates/a/src/a.rs", None, Some(text("a", 300))), file("docs/a.md", None, Some(text("a", 900)))]), []);
        let message = within(&Change { files: vec![file("node/a.mjs", None, Some(text("a", 400)))] });
        assert!(message.is_err_and(|text| text.contains("node/a.mjs: 400 行 (上限 300)")));
    }

    #[test]
    fn a_moved_file_keeps_its_own_limit() {
        let from = |new: String| found(vec![file("crates/a/src/a.rs", Some(text("a", 500)), None), file("crates/b/src/a.rs", None, Some(new))]);
        assert_eq!(from(text("a", 500)), []);
        assert_eq!(from(text("a", 501)), [("crates/b/src/a.rs".to_owned(), 501, 500)]);
        // 関係のないファイルを消しても、新しいファイルの上限は上がらない。
        assert_eq!(from(text("b", 400)), [("crates/b/src/a.rs".to_owned(), 400, 300)]);
    }

    proptest! {
        /// 直したファイルが通るのは、上限までか、前より増えていないとき。
        #[test]
        fn a_changed_file_never_grows_past_the_limit(old in 0_usize..700, new in 0_usize..700) {
            let passes = found(vec![file("crates/a/src/a.rs", Some(text("a", old)), Some(text("b", new)))]).is_empty();
            prop_assert_eq!(passes, new <= MOST || new <= old);
        }

        /// 通った変更を続けても、行数は前の大きいほうと上限を超えない。
        #[test]
        fn passing_changes_only_shrink_a_long_file(sizes in prop::collection::vec(0_usize..700, 1..8)) {
            let mut now = 650_usize;
            for next in sizes {
                if found(vec![file("crates/a/src/a.rs", Some(text("a", now)), Some(text("a", next)))]).is_empty() {
                    prop_assert!(next <= now.max(MOST));
                    now = next;
                }
            }
            prop_assert!(now <= 650);
        }
    }
}
