//! 構成表 (architecture.toml) と実際の crate の照合。
//!
//! 型と可視性と Cargo の依存で防げるものはそちらで防ぐ。ここでは、言語の仕組みでは表せない
//! 「どの crate が何に触れてよいか」を表から確かめる。

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::syntax::Facts;
use crate::{Repo, Report};

mod globals;
mod graph;

#[cfg(test)]
mod tests;

pub(crate) use globals::{host_io, mutable_globals, real_time};
pub(crate) use graph::{dependencies, normal_dependencies, shipped, shipped_btree};

pub(crate) const ARCHITECTURE: &str = "architecture.toml";

/// 表の一つの component。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Component {
    /// `[component.NAME]` の NAME。読んだ後に埋める。
    #[serde(skip)]
    pub(crate) name: String,
    /// 表の中の `[component.NAME]` の行 (1 始まり)。読んだ後に埋める。
    #[serde(skip)]
    pub(crate) line: usize,
    /// 何をする component か (人が読むための文)。
    pub(crate) about: String,
    pub(crate) dependencies: Vec<String>,
    /// `optional = true` を付けた依存としてだけ書いてよいもの (feature が選び、製品の形には入らない)。
    #[serde(default)]
    pub(crate) optional: Vec<String>,
    #[serde(rename = "unsafe")]
    pub(crate) unsafe_allowed: bool,
    pub(crate) host_io: Vec<String>,
    /// std の外でホストに触れる道筋 (sake-node の `crate::imports` など)。host_io のファイルだけが使う。
    pub(crate) io_paths: Vec<String>,
    pub(crate) real_time: Vec<String>,
    /// thread_local! を持ってよいファイル。
    pub(crate) thread_locals: Vec<String>,
    /// プロセスの全体で共有する可変な static を持ってよいファイル。
    pub(crate) process_globals: Vec<String>,
    /// 実行ファイル (src/main.rs・src/bin/・Cargo.toml の `[[bin]]`) を持ってよいか。使う人へのコマンドは
    /// sake-cli の一つだけで、他に持つのは開発の道具。
    #[serde(default)]
    pub(crate) executable: bool,
    /// 試験と開発の道具だけが使う crate か。そうでない crate は、製品の形に入る依存 (dev-dependencies でも feature が選ぶ
    /// 依存でもないもの) に書けない。
    #[serde(default)]
    pub(crate) test_only: bool,
    /// ワークスペースの lint のうち、この crate の表に書かないもの。理由を表の注釈に書く。
    #[serde(default)]
    pub(crate) omits: Vec<String>,
    /// 理由を書かずに代わりの値を選んでいる所 (`unwrap_or` など) の数の上限。
    #[serde(default)]
    pub(crate) unexplained: usize,
    /// 同じ基本の型の引数を二つ以上取る `pub fn` の数の上限。
    #[serde(default)]
    pub(crate) swappable: usize,
    /// `sake` に依存する crate の中の計算の上限 (規則 shell-calculations)。
    #[serde(default)]
    pub(crate) calculations: usize,
    /// 純粋な crate の、性質の試験も証明も無い pub fn の上限 (規則 unproven-calculations)。
    #[serde(default)]
    pub(crate) unproven: usize,
    /// Flux の検査を外した所 (`#[flux_rs::trusted]`) の上限 (規則 flux-trusted)。
    #[serde(default)]
    pub(crate) trusted: usize,
}

/// 配る crate と、その製品のファイルの道筋と事実 (build.rs・試験・証明を除く)。
pub(crate) fn shipped_facts<'r>(repo: &'r Repo, report: &mut Report) -> Vec<(Component, Vec<(&'r str, &'r Facts)>)> {
    let mut out = Vec::new();
    for component in shipped(repo, report) {
        let mut files = Vec::new();
        for (relative, path) in sources(repo, &component) {
            if relative != "build.rs" && !is_test(path) && let Some(facts) = repo.facts(path, report) {
                files.push((path, facts));
            }
        }
        out.push((component, files));
    }
    out
}

/// 試験か証明のファイルか (crate の `tests/` の下、モジュールの `tests.rs`・`tests/`、`proofs.rs`)。
pub(crate) fn is_test(path: &str) -> bool {
    path.ends_with("/tests.rs") || path.contains("/tests/") || path.ends_with("/proofs.rs")
}

/// 直し切っていない書き方の、crate ごとの上限。
pub(crate) struct Ceiling<'a> {
    /// 表のキー。
    pub(crate) key: &'a str,
    /// 上限 (書かなければ 0)。
    pub(crate) most: usize,
    /// 数えているもの。
    pub(crate) what: &'a str,
    /// 直し方。
    pub(crate) how: &'a str,
}

impl Ceiling<'_> {
    /// `places` (道筋・行・そこで何が悪いか) を上限と比べる。上限が 0 なら全ての場所を挙げる。
    pub(crate) fn hold(&self, component: &Component, places: &[(&str, usize, String)], report: &mut Report) {
        let Self { key, most, what, how } = self;
        if *most == 0 {
            for (path, line, why) in places {
                report.add(path, *line, format!("{why}。{how}"));
            }
        } else if places.is_empty() {
            report.add(ARCHITECTURE, component.line, format!("{}: {what}はもう無い。{key} を消す", component.name));
        } else if places.len() > *most {
            report.add(ARCHITECTURE, component.line, format!("{}: {what}が {} か所あり、上限の {most} を超えた。{how}", component.name, places.len()));
        }
    }
}

impl Component {
    pub(crate) fn root(&self) -> String {
        format!("crates/{}/", self.name)
    }
}

/// 表の全体。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    component: BTreeMap<String, Spanned<Component>>,
}

/// 表を読む (表に書いた順)。読めなければ報告して空。
pub(crate) fn components(repo: &Repo, report: &mut Report) -> Vec<Component> {
    let Some(table) = doc::load::<Table>(repo, ARCHITECTURE, report) else { return Vec::new() };
    let mut out: Vec<Component> =
        table.value.component.iter().map(|(name, entry)| Component { name: name.clone(), line: table.line(entry), ..entry.get_ref().clone() }).collect();
    out.sort_by_key(|component| component.line);
    out
}

/// component の Rust のファイル (src/ 以下と build.rs)。パスは crate からの相対。
pub(crate) fn sources<'a>(repo: &'a Repo, component: &Component) -> Vec<(String, &'a str)> {
    let root = component.root();
    repo.under("crates/", ".rs")
        .filter_map(|(path, _)| {
            let relative = path.strip_prefix(root.as_str())?;
            (relative.starts_with("src/") || relative == "build.rs").then(|| (relative.to_owned(), path))
        })
        .collect()
}
