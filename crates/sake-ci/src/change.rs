//! 二つのコミットの間の変更。git の出力を読むだけで、git は呼ばない。

use std::ops::Range;

/// 続いた行の変更。行は 1 から数える。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    /// 前の行。足しただけなら空。
    pub old: Range<usize>,
    /// 後の行。消しただけなら空。
    pub new: Range<usize>,
}

/// 変えたファイル。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// リポジトリの頂からの道。
    pub path: String,
    /// 変える前の中身。足したファイルなら無い。
    pub old: Option<String>,
    /// 変えた後の中身。消したファイルなら無い。
    pub new: Option<String>,
    /// 変えた行。
    pub hunks: Vec<Hunk>,
}

impl File {
    /// 足した行 (並べ替えただけの行は数えない)。
    pub fn added(&self) -> impl Iterator<Item = &str> {
        let old: std::collections::BTreeSet<&str> = self.old.iter().flat_map(|text| text.lines()).collect();
        self.new.iter().flat_map(|text| text.lines()).filter(move |line| !old.contains(line))
    }
}

/// 変更の全て。
#[derive(Debug, Clone, Default)]
pub struct Change {
    /// 変えたファイル。
    pub files: Vec<File>,
}

impl Change {
    /// 変えたファイルの道。
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.iter().map(|file| file.path.as_str())
    }

    /// `path` を変えたなら、その変更。
    #[must_use]
    pub fn file(&self, path: &str) -> Option<&File> {
        self.files.iter().find(|file| file.path == path)
    }

    /// `under` のどれかで始まる道を変えたか。
    #[must_use]
    pub fn touches(&self, under: &[&str]) -> bool {
        self.paths().any(|path| under.iter().any(|start| path.starts_with(start)))
    }
}

/// `git diff -U0 --no-renames --no-prefix` の一行 `@@ -始まり,行数 +始まり,行数 @@` の片側。
fn side(text: &str) -> Option<Range<usize>> {
    let (at, count) = text.split_once(',').unwrap_or((text, "1"));
    let (at, count): (usize, usize) = (at.parse().ok()?, count.parse().ok()?);
    Some(at..at.checked_add(count)?)
}

/// `git diff -U0 --no-renames --no-prefix` の出力から、ファイルの道と変えた行の組を読む。
#[must_use]
pub fn hunks(diff: &str) -> Vec<(&str, Vec<Hunk>)> {
    let mut found: Vec<(&str, Vec<Hunk>)> = Vec::new();
    for line in diff.lines() {
        if let Some(both) = line.strip_prefix("diff --git ") {
            // 名前を変えたとは見なさないので、`名前 名前` の二つは同じ。
            found.push((&both[..both.len() / 2], Vec::new()));
        } else if let Some((ranges, _)) = line.strip_prefix("@@ -").and_then(|rest| rest.split_once(" @@"))
            && let Some((old, new)) = ranges.split_once(" +")
            && let (Some(old), Some(new)) = (side(old), side(new))
            && let Some((_, hunks)) = found.last_mut()
        {
            hunks.push(Hunk { old, new });
        }
    }
    found
}

/// 二つの中身から変更を作る (同じ行の頭と終わりを除いた一つの続き)。
#[cfg(test)]
pub(crate) fn edit(path: &str, old: Option<&str>, new: Option<&str>) -> File {
    let lines = |text: Option<&str>| text.unwrap_or("").lines().map(str::to_owned).collect::<Vec<_>>();
    let (before, after) = (lines(old), lines(new));
    let (head, tail) = sake_guestbuild::record::unchanged(&before, &after);
    let changed = |lines: &[String]| head.saturating_add(1)..lines.len().saturating_sub(tail).saturating_add(1);
    let hunk = Hunk { old: changed(&before), new: changed(&after) };
    File { path: path.to_owned(), old: old.map(str::to_owned), new: new.map(str::to_owned), hunks: vec![hunk] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diff_gives_the_changed_lines_of_each_file() {
        let diff = "diff --git a/b.rs a/b.rs\nindex 1..2 100644\n--- a/b.rs\n+++ a/b.rs\n@@ -3 +3,2 @@ fn x() {\n-@@ -9 +9 @@\n+diff --git c c\n+y\n@@ -8,2 +9,0 @@\n-a\n-b\ndiff --git n n\nnew file mode 100644\n";
        assert_eq!(hunks(diff), [("a/b.rs", vec![Hunk { old: 3..4, new: 3..5 }, Hunk { old: 8..10, new: 9..9 }]), ("n", vec![])]);
    }

    #[test]
    fn moved_lines_are_not_added() {
        assert_eq!(edit("t", Some("a\nb\n"), Some("b\nc\na\n")).added().collect::<Vec<_>>(), ["c"]);
        assert_eq!(edit("t", None, Some("a\n")).added().collect::<Vec<_>>(), ["a"]);
    }
}
