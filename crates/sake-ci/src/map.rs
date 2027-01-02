//! どの試験がどの関数を通るかの表。毎朝の run が、計測を入れた試験を実際に走らせて作る。

use std::collections::{BTreeMap, BTreeSet};

use crate::change::Change;
use crate::symbol;

/// 表を残す artifact の名前。
///
/// 表は途中結果の置き場 (actions/cache) に置かない: 置き場は全部で 10 GB を超えると古い順に消し、表が消えると全ての PR が
/// 全ての試験を走らせる (2026-12-26 の 13:50 に消え、試験のジョブが 25 分かける四つ組になって順番待ちが数時間になった)。
pub const ARTIFACT: &str = "maps";

#[derive(serde::Deserialize)]
struct Artifacts {
    artifacts: Vec<Artifact>,
}

#[derive(serde::Deserialize)]
struct Artifact {
    id: u64,
    expired: bool,
    created_at: String,
    workflow_run: Origin,
}

#[derive(serde::Deserialize)]
struct Origin {
    head_branch: String,
    repository_id: u64,
    head_repository_id: u64,
}

/// artifact の一覧の答え (`actions/artifacts?name=maps`) のうち、使う表の番号: この repo の main の run が残した、期限の
/// 切れていない一番新しいもの。fork の PR も同じ名前の artifact を残せるので、枝の名前だけでは選ばない。
///
/// # Errors
///
/// 答えを読めない。
pub fn latest(answer: &str) -> Result<Option<u64>, String> {
    let list: Artifacts = serde_json::from_str(answer).map_err(|error| format!("artifact の一覧: {error}"))?;
    let ours = list.artifacts.into_iter().filter(|artifact| !artifact.expired && artifact.workflow_run.head_branch == "main" && artifact.workflow_run.head_repository_id == artifact.workflow_run.repository_id);
    Ok(ours.max_by(|a, b| a.created_at.cmp(&b.created_at)).map(|artifact| artifact.id))
}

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

    /// ファイル `path` を通る試験。表が一つも知らなければ (新しいか、表を作った後に分けた・移したファイル)、知っている一番近い所を通る
    /// 試験: 同じディレクトリ、そのモジュールのファイル (`a/b.rs`)、上のディレクトリの順。分けたばかりのファイルの関数だけを変えた
    /// PR 1991 は、何も選ばずに緑になった。
    #[must_use]
    pub fn near(&self, path: &str) -> BTreeSet<Test> {
        let folders = path.rmatch_indices('/').map(|(at, _)| &path[..=at]).take_while(|folder| folder.contains("/src/"));
        let around = folders.flat_map(|folder| [self.through_folder(folder), self.through_file(&format!("{}.rs", folder.trim_end_matches('/')))]);
        std::iter::once(self.through_file(path)).chain(around).find(|tests| !tests.is_empty()).unwrap_or_default()
    }

    /// 製品のソースを変えたときに走らせる、表に無いゲスト (`list` は guest/guests.toml)。表を作った後に足したゲストは、どの関数を
    /// 通るか分からない。毎朝の run が走らないと表は古くなり、足したゲストが選ばれないまま PR が緑になる (PR 1991 と d2dgditext)。
    /// 呼ぶ側は既定のホストの試験だけを走らせる: 全てのホストの試験は一本が 60 秒を超えるものがあり、表が古いと数百本になる (PR の試験が
    /// 2 分から 16 分になった)。
    #[must_use]
    pub fn unseen(&self, change: &Change, list: &str) -> Vec<String> {
        let product = |path: &str| path.starts_with("crates/") && path.contains("/src/") && !["crates/sake-ci/", "crates/sake-lint/"].iter().any(|tool| path.starts_with(tool));
        if !change.paths().any(product) {
            return Vec::new();
        }
        let seen: BTreeSet<&str> = self.tests().filter(|test| test.binary == "sake::guests").filter_map(|test| test.name.split("::").next()).collect();
        let list = list.parse::<toml::Table>().unwrap_or_default();
        let rows = list.get("guest").and_then(toml::Value::as_array).into_iter().flatten();
        let golden = rows.filter(|row| row.get("golden").and_then(toml::Value::as_bool) == Some(true)).filter_map(|row| row.get("name")?.as_str());
        golden.filter(|name| !seen.contains(name)).map(str::to_owned).collect()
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

    fn artifact(id: u64, expired: bool, at: &str, branch: &str, from: u64) -> String {
        format!(r#"{{"id":{id},"expired":{expired},"created_at":"{at}","workflow_run":{{"head_branch":"{branch}","repository_id":1,"head_repository_id":{from}}}}}"#)
    }

    #[test]
    fn the_newest_table_of_main_is_used() {
        let list = [artifact(1, false, "2026-12-25T00:00:00Z", "main", 1), artifact(2, false, "2026-12-26T00:00:00Z", "main", 1), artifact(3, true, "2026-12-27T00:00:00Z", "main", 1), artifact(4, false, "2026-12-27T00:00:00Z", "topic", 1), artifact(5, false, "2026-12-27T00:00:00Z", "main", 9)];
        assert_eq!(latest(&format!(r#"{{"artifacts":[{}]}}"#, list.join(","))), Ok(Some(2)));
        assert_eq!(latest(r#"{"artifacts":[]}"#), Ok(None));
        assert!(latest("{}").is_err());
    }

    #[test]
    fn the_workflows_keep_and_fetch_the_table_as_the_artifact() {
        let kept = format!("name: {ARTIFACT}\n          path: target/maps\n");
        let maps = include_str!("../../../.github/workflows/maps.yml");
        assert!(maps.contains(&kept) && !maps.contains("actions/cache/save"));
        // 打ち切られた組の記録は残らず、表ができない。
        assert!(maps.contains("    timeout-minutes: 180\n"));
        // 週のどの日も表を作り直す。日曜の抜けた表は、足したゲストを知らないまま PR に使われた。
        for workflow in [include_str!("../../../.github/workflows/nightly.yml"), include_str!("../../../.github/workflows/weekly.yml")] {
            assert!(workflow.contains("uses: ./.github/workflows/maps.yml"));
        }
        assert_eq!(include_str!("../../../.github/workflows/ci.yml").matches("sake-ci fetch-maps").count(), 2);
    }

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
    fn a_file_split_after_the_map_was_made_runs_the_tests_of_where_it_came_from() {
        let found = map(&[("a x", &["crates/a/src/d2d/text.rs|draw"]), ("a y", &["crates/a/src/other.rs|f"])]);
        let split = "crates/a/src/d2d/text/raster.rs";
        let names = |tests: BTreeSet<Test>| tests.into_iter().map(|test| test.name).collect::<String>();
        assert_eq!(names(found.near(split)), "x");
        assert_eq!(names(found.near("crates/a/src/new/more.rs")), "xy");
        let sources = crate::repo::repo(&[(split, "fn draw() {\n    b();\n}\n"), ("crates/a/Cargo.toml", ""), ("crates/a/src/lib.rs", "")]);
        let file = crate::change::edit(split, Some("fn draw() {\n    a();\n}\n"), Some("fn draw() {\n    b();\n}\n"));
        let chosen = crate::suite::select(&crate::change::Change { files: vec![file] }, Some(&found), &sources, crate::reach::Reach::Main);
        let Ok(crate::pick::Choice::Some(picked)) = chosen else { panic!("{chosen:?}") };
        assert_eq!(names(picked.known), "x");
    }

    #[test]
    fn a_product_change_runs_the_guests_the_map_has_never_seen() {
        let found = map(&[("sake::guests old::t", &["crates/a/src/lib.rs|f"])]);
        let list = "[[guest]]\nname = \"old\"\ngolden = true\n\n[[guest]]\nname = \"new\"\ngolden = true\n\n[[guest]]\nname = \"own\"\n";
        let unseen = |path: &str| found.unseen(&crate::change::Change { files: vec![crate::change::edit(path, Some("a"), Some("b"))] }, list);
        assert_eq!(unseen("crates/a/src/lib.rs"), ["new"]);
        for path in ["crates/sake-ci/src/map.rs", "crates/sake-lint/src/lib.rs", "docs/a.md"] {
            assert!(unseen(path).is_empty(), "{path}");
        }
    }

    #[test]
    fn an_unseen_guest_runs_only_on_the_default_host() {
        let sources = crate::repo::repo(&[("guest/guests.toml", "[[guest]]\nname = \"new\"\ngolden = true\n"), ("crates/sake/Cargo.toml", ""), ("crates/sake/tests/guests.rs", ""), ("crates/sake/src/lib.rs", "")]);
        let file = crate::change::edit("crates/sake/src/lib.rs", Some("fn f() {}\n"), Some("fn f() { g() }\n"));
        let chosen = crate::suite::select(&crate::change::Change { files: vec![file] }, Some(&map(&[])), &sources, crate::reach::Reach::Main);
        let Ok(crate::pick::Choice::Some(picked)) = chosen else { panic!("{chosen:?}") };
        assert_eq!(picked.known.iter().map(|test| test.name.as_str()).collect::<Vec<_>>(), ["new::the_default_host_matches_windows"]);
        assert!(picked.fresh.is_empty(), "{:?}", picked.fresh);
    }

    #[test]
    fn the_map_is_read_back() {
        let made = map(&[("a::b x", &["f"]), ("a y", &[])]);
        let text = serde_json::to_string(&made).unwrap_or_default();
        assert_eq!(serde_json::from_str::<Map>(&text).ok(), Some(made));
    }
}
