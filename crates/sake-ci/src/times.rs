//! ビルドの途中結果 (target/) を、次の run が変えた所だけ作り直す形で引き継ぐための、ソースの時刻。
//!
//! cargo はソースの更新の時刻が、前に作ったときより新しいかで作り直しを決めるので、取り出したばかりの (全ての時刻が今の) ソースでは、target/ を戻しても
//! 全てを作り直す。ソースの一覧 (中身のハッシュと、CI がその中身を初めて見た時刻) を target/ に置き、次の run は、中身の同じファイルと、下に変わりの
//! 無いディレクトリの時刻をその時刻へ戻す。

use std::collections::{BTreeMap, BTreeSet};

/// 一つの道の、中身のハッシュ (ディレクトリは [`FOLDER`]) と、その中身を初めて見た時刻 (UNIX の秒)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// 中身のハッシュ。
    pub hash: String,
    /// 時刻。
    pub at: u64,
}

/// ディレクトリのハッシュの欄。
const FOLDER: &str = "-";

/// 道 -> 見た中身。
pub type Times = BTreeMap<String, Seen>;

/// `path` の上の全てのディレクトリ。頂は `.`。
fn above(path: &str) -> impl Iterator<Item = &str> {
    std::iter::once(".").chain(path.match_indices('/').map(|(at, _)| &path[..at]))
}

/// 前の一覧 `before` と、今のファイルのハッシュ `files` から、時刻 `now` に見た一覧と、中身の変わったファイルを作る。
#[must_use]
pub fn seen(before: &Times, files: &BTreeMap<String, String>, now: u64) -> (Times, BTreeSet<String>) {
    let same = |path: &&String| before.get(*path).map(|seen| &seen.hash) == files.get(*path);
    let changed: BTreeSet<String> = files.keys().chain(before.iter().filter(|(_, seen)| seen.hash != FOLDER).map(|(path, _)| path)).filter(|path| !same(path)).cloned().collect();
    let moved: BTreeSet<&str> = changed.iter().flat_map(|path| above(path)).collect();
    let since = |path: &str, moved: bool| before.get(path).filter(|_| !moved).map_or(now, |seen| seen.at);
    let mut times: Times = files.keys().flat_map(|path| above(path)).map(|folder| (folder.to_owned(), Seen { hash: FOLDER.to_owned(), at: since(folder, moved.contains(folder)) })).collect();
    times.extend(files.iter().map(|(path, hash)| (path.clone(), Seen { hash: hash.clone(), at: since(path, changed.contains(path)) })));
    (times, changed)
}

/// 一覧の文。
#[must_use]
pub fn written(times: &Times) -> String {
    times.iter().fold(String::new(), |text, (path, Seen { hash, at })| text + &format!("{at} {hash} {path}\n"))
}

/// 一覧の文を読む。
#[must_use]
pub fn read(text: &str) -> Option<Times> {
    let row = |line: &str| {
        let mut parts = line.splitn(3, ' ');
        let (at, hash, path) = (parts.next()?.parse().ok()?, parts.next()?, parts.next()?);
        Some((path.to_owned(), Seen { hash: hash.to_owned(), at }))
    };
    text.lines().map(row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(rows: &[(&str, &str)]) -> BTreeMap<String, String> {
        rows.iter().map(|(path, hash)| ((*path).to_owned(), (*hash).to_owned())).collect()
    }

    #[test]
    fn only_changed_files_and_the_directories_above_them_are_new() {
        let (first, all) = seen(&Times::new(), &files(&[("a/same.rs", "1"), ("a/b/edited.rs", "1"), ("c/same.rs", "1"), ("d/gone.rs", "1"), ("d/日本語 名.c", "1")]), 100);
        assert!(first.values().all(|seen| seen.at == 100) && all.len() == 5);
        let Some(kept) = read(&written(&first)) else { panic!("書いた一覧を読めない") };
        assert_eq!(kept, first);
        let now = files(&[("a/same.rs", "1"), ("a/b/edited.rs", "2"), ("c/same.rs", "1"), ("d/日本語 名.c", "1"), ("e/new.rs", "1")]);
        let (second, changed) = seen(&kept, &now, 200);
        assert_eq!(changed, ["a/b/edited.rs", "d/gone.rs", "e/new.rs"].map(str::to_owned).into());
        let at = |wanted: u64| second.iter().filter(|(_, seen)| seen.at == wanted).map(|(path, _)| path.as_str()).collect::<Vec<_>>();
        assert_eq!(at(200), [".", "a", "a/b", "a/b/edited.rs", "d", "e", "e/new.rs"]);
        assert_eq!(at(100), ["a/same.rs", "c", "c/same.rs", "d/日本語 名.c"]);
        assert_eq!(seen(&second, &now, 300), (second, BTreeSet::new()));
    }

    #[test]
    fn a_broken_list_is_not_read() {
        assert_eq!(read("x - a\n"), None);
        assert_eq!(read(""), Some(Times::new()));
    }
}
