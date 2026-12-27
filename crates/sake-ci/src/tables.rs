//! 関数の表の全体を Windows の記録や互いと突き合わせる試験。表に行を足しても試験の通る関数は変わらないので、通った関数からは選べない
//! (user32 に export に無い行を足した PR 656 は、これを走らせずに main を壊した)。
//!
//! 一覧は持たず、表 (`ORDINALS`・`SHELF`) の名前を書いた結合試験の全てにする: 手で書いた一覧は `x64exports` を落としていた (PR 1961)。

use std::collections::BTreeSet;

use crate::code::in_name;
use crate::repo::Repo;
use crate::suite::binaries;

/// 表の全体を読める名前。
const NAMES: [&str; 2] = ["ORDINALS", "SHELF"];

/// 表の全体を調べる試験の実行ファイル。
#[must_use]
pub fn tables(repo: &Repo) -> BTreeSet<String> {
    let reads = |text: &str| text.split(|c: char| !in_name(c)).any(|word| NAMES.contains(&word));
    repo.under("crates/", ".rs").filter(|(path, text)| path.contains("/tests/") && reads(text)).flat_map(|(path, _)| binaries(repo, path)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::repo;

    #[test]
    fn every_integration_test_that_names_a_table_is_one() {
        let source = include_str!("../../sake/tests/x64exports.rs");
        let found = tables(&repo(&[("crates/sake/tests/x64exports.rs", source), ("crates/sake/tests/other.rs", "fn f() {}\n")]));
        assert_eq!(found.into_iter().collect::<Vec<_>>(), ["sake::x64exports"]);
    }
}
