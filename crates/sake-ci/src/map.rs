//! どの試験がどの関数を通るかの表。毎朝の run が、計測を入れた試験を実際に走らせて作る。

use std::collections::{BTreeMap, BTreeSet};

use crate::symbol;

/// 一つの試験 (nextest の呼び方)。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct Test {
    /// 実行ファイル: crate の名前 (単体試験) か `crate::試験のファイル` か `crate::bin/実行ファイル`。
    pub binary: String,
    /// 試験の名前 (`menu::picks`)。
    pub name: String,
}

impl Test {
    /// 試験の関数の名前。
    #[must_use]
    pub fn function(&self) -> &str {
        self.name.rsplit("::").next().unwrap_or(&self.name)
    }
}

/// 関数の番号。[`Map::functions`] の位置。
type Function = u32;

/// 表。
#[derive(Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Map {
    /// 関数 (`ファイル|関数`)。並びの順。
    functions: Vec<String>,
    /// 試験と、通った関数。
    reached: Vec<(Test, Vec<Function>)>,
}

/// 関数の表での名前。
fn key(path: &str, function: &str) -> String {
    format!("{path}|{function}")
}

impl Map {
    /// 試験の通った関数 (`ファイル|関数`) から表を作る。
    ///
    /// # Errors
    ///
    /// 関数が多すぎて番号が足りない。
    pub fn new(reached: &BTreeMap<Test, BTreeSet<String>>) -> Result<Self, String> {
        let functions: BTreeSet<&String> = reached.values().flatten().collect();
        let numbers = functions.iter().enumerate().map(|(at, name)| Ok((*name, Function::try_from(at)?))).collect::<Result<BTreeMap<_, _>, std::num::TryFromIntError>>().map_err(|_| "関数が多すぎる".to_owned())?;
        let reached = reached.iter().map(|(test, names)| (test.clone(), names.iter().filter_map(|name| numbers.get(name).copied()).collect())).collect();
        Ok(Self { functions: functions.into_iter().cloned().collect(), reached })
    }

    /// 表にある全ての試験。
    pub fn tests(&self) -> impl Iterator<Item = &Test> {
        self.reached.iter().map(|(test, _)| test)
    }

    /// 試験ごとの、通る関数の数。
    #[must_use]
    pub fn weights(&self) -> BTreeMap<&Test, usize> {
        self.reached.iter().map(|(test, functions)| (test, functions.len())).collect()
    }

    /// 番号の範囲 `wanted` の関数のどれかを通る試験。
    fn reaching(&self, wanted: std::ops::Range<usize>) -> BTreeSet<Test> {
        let below = |at: &Function, end: usize| usize::try_from(*at).is_ok_and(|at| at < end);
        let count = |functions: &[Function], end: usize| functions.partition_point(|at| below(at, end));
        self.reached.iter().filter(|(_, functions)| count(functions, wanted.start) < count(functions, wanted.end)).map(|(test, _)| test.clone()).collect()
    }

    /// 名前が `start` で始まる関数のどれかを通る試験。
    fn starting(&self, start: &str) -> BTreeSet<Test> {
        let from = self.functions.partition_point(|name| name.as_str() < start);
        let to = self.functions.partition_point(|name| name.as_str() < start || name.starts_with(start));
        self.reaching(from..to)
    }

    /// ファイル `path` の関数 `function` を通る試験。
    #[must_use]
    pub fn through(&self, path: &str, function: &str) -> BTreeSet<Test> {
        self.functions.binary_search(&key(path, function)).map_or_else(|_| BTreeSet::new(), |at| self.reaching(at..at.saturating_add(1)))
    }

    /// ファイル `path` のどれかの関数を通る試験。
    #[must_use]
    pub fn through_file(&self, path: &str) -> BTreeSet<Test> {
        self.starting(&key(path, ""))
    }

    /// `/` で終わるディレクトリ `folder` のどれかの関数を通る試験。
    #[must_use]
    pub fn through_folder(&self, folder: &str) -> BTreeSet<Test> {
        self.starting(folder)
    }
}

/// 飾りの名前から、このリポジトリのソースの関数を引く。
#[derive(Debug)]
pub struct Sources<'a> {
    /// crate の、コンパイラの呼ぶ名前 -> ソースのディレクトリ。
    crates: BTreeMap<String, &'a str>,
    files: BTreeSet<&'a str>,
}

impl<'a> Sources<'a> {
    /// リポジトリの全てのファイルの道 `files` から。
    #[must_use]
    pub fn new(files: impl Iterator<Item = &'a str>) -> Self {
        let files: BTreeSet<&str> = files.collect();
        let crates = files.iter().filter_map(|path| path.strip_suffix("/lib.rs")).filter_map(|source| Some((source.strip_prefix("crates/")?.strip_suffix("/src")?.replace('-', "_"), source))).collect();
        Self { crates, files }
    }

    /// 飾りの名前 `symbol` の関数の表での名前。このリポジトリの crate の関数でなければ無い。
    #[must_use]
    pub fn key(&self, symbol: &str) -> Option<String> {
        let place = symbol::place(symbol)?;
        let source = self.crates.get(place.package)?;
        let file = (1..=place.modules.len()).rev().find_map(|count| {
            let base = format!("{source}/{}", place.modules.iter().take(count).copied().collect::<Vec<_>>().join("/"));
            [format!("{base}.rs"), format!("{base}/mod.rs")].into_iter().find(|path| self.files.contains(path.as_str()))
        });
        Some(key(&file.unwrap_or_else(|| format!("{source}/lib.rs")), place.function))
    }
}

/// 試験を作る。
#[cfg(test)]
pub(crate) fn test(row: &str) -> Test {
    let (binary, name) = row.split_once(' ').unwrap_or((row, ""));
    Test { binary: binary.to_owned(), name: name.to_owned() }
}

/// 試験と通る関数から表を作る。
#[cfg(test)]
pub(crate) fn map(rows: &[(&str, &[&str])]) -> Map {
    let reached = rows.iter().map(|(row, functions)| (test(row), functions.iter().map(|name| (*name).to_owned()).collect())).collect();
    Map::new(&reached).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_symbol_is_found_in_the_file_of_its_module() {
        let sources = Sources::new(["crates/sake-a/src/lib.rs", "crates/sake-a/src/win/path.rs", "crates/sake-a/src/run/mod.rs", "crates/b/src/main.rs"].into_iter());
        assert_eq!(sources.key("_RNvNtNtCs1_6sake_a3win4path6rename").as_deref(), Some("crates/sake-a/src/win/path.rs|rename"));
        assert_eq!(sources.key("_RNvMs_NtCs1_6sake_a3runNtB4_6Runner4step").as_deref(), Some("crates/sake-a/src/run/mod.rs|step"));
        assert_eq!(sources.key("_RNvNtNtCs1_6sake_a3win5inner6rename").as_deref(), Some("crates/sake-a/src/lib.rs|rename"));
        assert_eq!(sources.key("_RNvNtCs1_4core3mem4swap"), None);
    }

    #[test]
    fn the_map_answers_by_function_file_and_folder() {
        let found = map(&[("a x", &["crates/a/src/b.rs|f", "crates/a/src/lib.rs|g"]), ("a y", &["crates/a/src/b.rs|ff"]), ("a z", &["crates/a/src/bb.rs|f"])]);
        let names = |tests: BTreeSet<Test>| tests.into_iter().map(|test| test.name).collect::<String>();
        assert_eq!(names(found.through("crates/a/src/b.rs", "f")), "x");
        assert_eq!(names(found.through("crates/a/src/b.rs", "none")), "");
        assert_eq!(names(found.through_file("crates/a/src/b.rs")), "xy");
        assert_eq!(names(found.through_folder("crates/a/src/")), "xyz");
        assert_eq!(names(found.through_folder("crates/b/")), "");
    }

    #[test]
    fn the_map_is_read_back() {
        let made = map(&[("a::b x", &["f"]), ("a y", &[])]);
        let text = serde_json::to_string(&made).unwrap_or_default();
        assert_eq!(serde_json::from_str::<Map>(&text).ok(), Some(made));
    }
}
