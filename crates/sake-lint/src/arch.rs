//! 構成表 (architecture.toml) と実際の crate の照合。
//!
//! 型と可視性と Cargo の依存で防げるものはそちらで防ぐ。ここでは、言語の仕組みでは表せない
//! 「どの crate が何に触れてよいか」を表から確かめる。

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::syntax::{Facts, Global};
use crate::{Repo, Report, syntax};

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
    /// 何も言わない契約の行をまだ消していないか (規則 contract-filler)。
    #[serde(default)]
    pub(crate) filler: bool,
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

/// ホストの I/O に触れる道筋 (別名を解いた道筋の、区切りごとの前置き)。プロセスの状態
/// (panic の hook、ホストのアロケータ、OS ごとの拡張、作業ディレクトリからの絶対パス) も含む。
pub(crate) const HOST_IO: [&str; 18] = [
    "std::fs",
    "std::net",
    "std::process",
    "std::env",
    "std::thread",
    "std::io::stdout",
    "std::io::stderr",
    "std::io::stdin",
    "std::io::Stdout",
    "std::io::Stderr",
    "std::io::Stdin",
    "std::os",
    "std::path::absolute",
    "std::panic::set_hook",
    "std::panic::take_hook",
    "std::backtrace",
    "std::alloc::System",
    "std::arch::is_x86_feature_detected",
];

/// 標準出力・標準エラーへ書くマクロと、ホストの CPU を調べるマクロ。
pub(crate) const HOST_IO_MACROS: [&str; 7] = ["print", "println", "eprint", "eprintln", "dbg", "is_x86_feature_detected", "is_aarch64_feature_detected"];

/// ファイルの系に問い合わせる `Path` のメソッド (std::fs を名指ししないで I/O になる)。
pub(crate) const HOST_IO_METHODS: [&str; 10] = ["exists", "try_exists", "is_file", "is_dir", "is_symlink", "metadata", "symlink_metadata", "canonicalize", "read_dir", "read_link"];

/// 実時間を読む道筋。
pub(crate) const REAL_TIME: [&str; 2] = ["std::time", "std::thread::sleep"];

/// 道筋 `patterns` (と、マクロ `macros`、メソッド `methods`、`foreign` なら外の関数の宣言) に触れる所。行と、触れたもの。
fn touches(repo: &Repo, path: &str, patterns: &[&str], macros: &[&str], methods: &[&str], foreign: bool, report: &mut Report) -> Vec<(usize, String)> {
    let Some(facts) = repo.facts(path, report) else { return Vec::new() };
    let mut found: Vec<(usize, String)> = facts.paths.iter().filter(|(_, used)| patterns.iter().any(|pattern| syntax::reaches(used, pattern))).cloned().collect();
    found.extend(facts.macros.iter().filter(|(_, name)| name.rsplit("::").next().is_some_and(|last| macros.contains(&last))).map(|(line, name)| (*line, format!("{name}!"))));
    found.extend(facts.methods.iter().filter(|(_, name)| methods.contains(&name.as_str())).map(|(line, name)| (*line, format!(".{name}()"))));
    if foreign {
        found.extend(facts.foreign.iter().map(|line| (*line, "extern { .. } (外の関数)".to_owned())));
    }
    found.sort();
    found.dedup_by_key(|(line, _)| *line);
    found
}

/// 並び `entries` (行と名前) で、前より名前の順で早いもの。
fn misplaced(entries: &[(usize, String)]) -> impl Iterator<Item = &(usize, String)> {
    entries.windows(2).filter_map(|pair| match pair {
        [before, after] if after.1 < before.1 => Some(after),
        _ => None,
    })
}

/// crate を足すたびに一行を足す表は、名前の順。末尾に足すと、並行する PR が同じ所でぶつかる。
fn ordered(repo: &Repo, components: &[Component], report: &mut Report) {
    let tables: Vec<(usize, String)> = components.iter().map(|component| (component.line, component.name.clone())).collect();
    let shared: Vec<(usize, String)> = crate::manifest::entries(repo.text("Cargo.toml"), "workspace.dependencies").into_iter().filter(|(_, name)| name == "sake" || name.starts_with("sake-")).collect();
    for (path, entries) in [(ARCHITECTURE, tables), ("Cargo.toml", shared)] {
        for (line, name) in misplaced(&entries) {
            report.add(path, *line, format!("{name} は名前の順の所に書く (末尾に足すと、並行する PR がぶつかる)"));
        }
    }
}

/// 依存は表に書いたものだけ。どの crate も表にあり、表の component は全て実在する。
pub(crate) fn dependencies(repo: &Repo, report: &mut Report) {
    let components = components(repo, report);
    ordered(repo, &components, report);
    for (path, text) in repo.under("crates/", "/Cargo.toml") {
        let Some(name) = path.strip_prefix("crates/").and_then(|rest| rest.strip_suffix("/Cargo.toml")) else { continue };
        if name.contains('/') {
            continue;
        }
        let Some(component) = components.iter().find(|component| component.name == name) else {
            report.add(path, 1, format!("architecture.toml に [component.{name}] が無い"));
            continue;
        };
        // 特定の環境だけの依存 ([target.'cfg(...)'.dependencies]) も同じ表で照合する。
        // `[target.'cfg(...)'.dependencies.NAME]` の形の表も、その環境の依存の表として数える。
        let mut targets: Vec<&str> = Vec::new();
        for header in text.lines().filter_map(|line| line.trim().strip_prefix('[').and_then(|rest| rest.strip_suffix(']'))).filter(|header| header.starts_with("target.")) {
            let section = [".build-dependencies", ".dependencies"].iter().find_map(|kind| header.rfind(&format!("{kind}.")).or_else(|| header.ends_with(kind).then(|| header.len().saturating_sub(kind.len()))).and_then(|at| header.get(..at.saturating_add(kind.len()))));
            if let Some(section) = section
                && !targets.contains(&section)
            {
                targets.push(section);
            }
        }
        let sections: Vec<&str> = ["dependencies", "build-dependencies"].into_iter().chain(targets).collect();
        for section in sections {
            for (line, dep) in crate::manifest::entries(text, section) {
                let optional = component.optional.contains(&dep) && text.lines().nth(line.saturating_sub(1)).is_some_and(|entry| entry.contains("optional = true"));
                if !component.dependencies.contains(&dep) && !optional {
                    report.add(path, line, format!("[{section}] の `{dep}`: {name} ({}) に architecture.toml が許す依存は {:?} だけ", component.about, component.dependencies));
                } else if !component.test_only && !optional && components.iter().any(|other| other.name == dep && other.test_only) {
                    report.add(path, line, format!("[{section}] の `{dep}`: test_only の crate は、test_only でない {name} の製品の依存にできない ([dev-dependencies] に書く)"));
                }
            }
        }
    }
    for component in components.iter().filter(|component| !component.executable) {
        let root = component.root();
        for (path, _) in repo.under(&root, ".rs") {
            let inner = path.strip_prefix(&root).unwrap_or(path);
            if inner == "src/main.rs" || inner.starts_with("src/bin/") {
                report.add(path, 1, format!("{}: executable = true でない crate の実行ファイル。使う人へのコマンドは `sake` のサブコマンドにする (crates/sake-cli/src/main.rs が振り分ける)", component.name));
            }
        }
        let manifest = format!("{root}Cargo.toml");
        for (at, line) in repo.text(&manifest).lines().enumerate() {
            if line.trim() == "[[bin]]" {
                report.add(&manifest, at.saturating_add(1), format!("{}: executable = true でない crate の [[bin]]", component.name));
            }
        }
    }
    for component in &components {
        if !repo.has(&format!("{}Cargo.toml", component.root())) {
            report.add(ARCHITECTURE, component.line, format!("{}: crates/{}/Cargo.toml が無い", component.name, component.name));
        }
    }
}

/// 表の中のファイルの一覧が実在するか。
fn listed_files_exist(repo: &Repo, component: &Component, files: &[String], what: &str, report: &mut Report) {
    for file in files {
        if !repo.has(&format!("{}{file}", component.root())) {
            report.add(ARCHITECTURE, component.line, format!("{}: {what} の `{file}` が無い", component.name));
        }
    }
}

/// ホストの I/O は host_io に書いたファイルだけ。
pub(crate) fn host_io(repo: &Repo, report: &mut Report) {
    for component in components(repo, report) {
        listed_files_exist(repo, &component, &component.host_io, "host_io", report);
        for (relative, path) in sources(repo, &component) {
            if component.host_io.contains(&relative) {
                // 外の関数を宣言するモジュールは、それを包む道筋として io_paths に載る (他のファイルが包みを
                // 通して I/O に触れるのを、規則 host-io が見つけられるように)。
                let declares = repo.facts(path, report).is_some_and(|facts| !facts.foreign.is_empty());
                let module = module_path(&relative);
                if declares && !module.as_ref().is_some_and(|module| component.io_paths.contains(module)) {
                    report.add(path, 1, format!("外の関数を宣言するモジュール {module:?} が {} の io_paths {:?} に無い", component.name, component.io_paths));
                }
                continue;
            }
            let patterns: Vec<&str> = HOST_IO.iter().copied().chain(component.io_paths.iter().map(String::as_str)).collect();
            for (line, found) in touches(repo, path, &patterns, &HOST_IO_MACROS, &HOST_IO_METHODS, true, report) {
                report.add(path, line, format!("`{found}`: {} でホストの I/O に触れてよいのは {:?} だけ", component.name, component.host_io));
            }
        }
    }
}

/// 配る wasm を作る crate。
const SHIPPED_ROOT: &str = "sake-node";

/// 標準の B 木。型ごとに本体が複製されて wasm が MB の単位で大きくなる。
const STD_BTREE: [&str; 8] = [
    "std::collections::BTreeMap",
    "std::collections::BTreeSet",
    "std::collections::btree_map",
    "std::collections::btree_set",
    "alloc::collections::BTreeMap",
    "alloc::collections::BTreeSet",
    "alloc::collections::btree_map",
    "alloc::collections::btree_set",
];

/// `[dependencies]` と、環境ごとの `[target.*.dependencies]` の名前 (build・試験だけの依存と、feature が選ぶ依存は配る物に入らない)。
pub(crate) fn normal_dependencies(repo: &Repo, component: &Component, report: &mut Report) -> Vec<String> {
    let Some(manifest) = doc::load::<toml::Table>(repo, &format!("{}Cargo.toml", component.root()), report) else { return Vec::new() };
    let targets = manifest.value.get("target").and_then(toml::Value::as_table).into_iter().flat_map(|targets| targets.values());
    let tables = manifest.value.get("dependencies").into_iter().chain(targets.filter_map(|target| target.get("dependencies")));
    let entries = tables.filter_map(toml::Value::as_table).flatten();
    entries.filter(|(_, spec)| spec.get("optional").and_then(toml::Value::as_bool) != Some(true)).map(|(name, _)| name.clone()).collect()
}

/// 全ての種類の依存 (試験と build の分も) の名前。
fn any_dependencies(repo: &Repo, component: &Component, report: &mut Report) -> Vec<String> {
    let Some(manifest) = doc::load::<toml::Table>(repo, &format!("{}Cargo.toml", component.root()), report) else { return Vec::new() };
    let targets = manifest.value.get("target").and_then(toml::Value::as_table).into_iter().flat_map(|targets| targets.values()).filter_map(toml::Value::as_table);
    let holders = core::iter::once(&manifest.value).chain(targets);
    holders.flat_map(|holder| ["dependencies", "dev-dependencies", "build-dependencies"].map(|kind| holder.get(kind))).flatten().filter_map(toml::Value::as_table).flat_map(|table| table.keys().cloned()).collect()
}

/// 配る wasm に入る component (sake-node と、そこから辿れる依存) と、どこからもまだ使われていない製品の部品。
///
/// 実行ファイルを持たず誰も頼らない crate は、いずれ製品につながる部品なので、つなぐ前から同じ決まりで見る。
pub(crate) fn shipped(repo: &Repo, report: &mut Report) -> Vec<Component> {
    let components = components(repo, report);
    let used: Vec<String> = components.iter().flat_map(|component| any_dependencies(repo, component, report)).collect();
    let waiting = components.iter().filter(|component| {
        let has = |file: &str| repo.under(&format!("{}{file}", component.root()), ".rs").next().is_some();
        has("src/lib.rs") && !has("src/main.rs") && !has("src/bin/") && !used.contains(&component.name)
    });
    let mut names: Vec<String> = core::iter::once(SHIPPED_ROOT.to_owned()).chain(waiting.map(|component| component.name.clone()).filter(|name| name != SHIPPED_ROOT)).collect();
    let mut out = Vec::new();
    while let Some(name) = names.get(out.len()).cloned() {
        let component = components.iter().find(|component| component.name == name);
        for dependency in component.into_iter().flat_map(|component| normal_dependencies(repo, component, report)) {
            if !names.contains(&dependency) {
                names.push(dependency);
            }
        }
        out.push(component);
    }
    out.into_iter().flatten().cloned().collect()
}

/// 配る wasm に入る crate は、標準の `BTreeMap`・`BTreeSet` でなく `sake_ordered` を使う。
pub(crate) fn shipped_btree(repo: &Repo, report: &mut Report) {
    for component in shipped(repo, report) {
        for (relative, path) in sources(repo, &component) {
            if relative == "build.rs" {
                continue;
            }
            for (line, found) in touches(repo, path, &STD_BTREE, &[], &[], false, report) {
                report.add(path, line, format!("`{found}`: {} は配る wasm に入る。sake_ordered の同じ名前の型を使う", component.name));
            }
        }
    }
}

/// crate の中の相対パス `relative` (src/ の下) のモジュールの道筋 (`src/imports.rs` は `crate::imports`)。
/// crate の根 (lib.rs・main.rs) と src/ の外は `None`。
fn module_path(relative: &str) -> Option<String> {
    let inner = relative.strip_prefix("src/")?.strip_suffix(".rs")?;
    let inner = inner.strip_suffix("/mod").unwrap_or(inner);
    (inner != "lib" && inner != "main").then(|| format!("crate::{}", inner.replace('/', "::")))
}

/// 実時間は real_time に書いたファイルだけ。他は kome の仮想時計を使う。
pub(crate) fn real_time(repo: &Repo, report: &mut Report) {
    for component in components(repo, report) {
        listed_files_exist(repo, &component, &component.real_time, "real_time", report);
        for (relative, path) in sources(repo, &component) {
            if component.real_time.contains(&relative) {
                continue;
            }
            for (line, found) in touches(repo, path, &REAL_TIME, &[], &[], false, report) {
                report.add(path, line, format!("`{found}`: {} で実時間を読んでよいのは {:?} だけ", component.name, component.real_time));
            }
        }
    }
}

/// 可変な大域の状態は、表の thread_locals (thread_local!) と process_globals (static) の
/// ファイルだけが持つ。他は状態を値として引数で渡す。
pub(crate) fn mutable_globals(repo: &Repo, report: &mut Report) {
    for component in components(repo, report) {
        listed_files_exist(repo, &component, &component.thread_locals, "thread_locals", report);
        listed_files_exist(repo, &component, &component.process_globals, "process_globals", report);
        for (relative, path) in sources(repo, &component) {
            let Some(facts) = repo.facts(path, report) else { continue };
            for &(line, kind) in &facts.globals {
                let (allowed, what) = match kind {
                    Global::Thread => (&component.thread_locals, "thread_local! は thread_locals"),
                    Global::Process => (&component.process_globals, "プロセスで共有する可変な static は process_globals"),
                };
                if !allowed.contains(&relative) {
                    report.add(path, line, format!("可変な大域の状態: {} で {what} のファイル {allowed:?} だけが持つ", component.name));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    /// 一つの component `a` の表。`rows` を足す。
    fn table(rows: &str) -> String {
        let empty = |key: &str| if rows.contains(key) { String::new() } else { format!("{key} = []\n") };
        let keys = ["dependencies", "host_io", "io_paths", "real_time", "thread_locals", "process_globals"].map(empty).concat();
        format!("[component.a]\nabout = \"a\"\nunsafe = false\n{keys}{rows}")
    }

    /// `a` の `src/lib.rs` に `text` を書いて、規則 `id` を当てる。
    fn in_lib(id: &str, rows: &str, text: &str) -> Vec<String> {
        found(id, &[("architecture.toml", &table(rows)), ("crates/a/Cargo.toml", "[package]\n"), ("crates/a/src/lib.rs", text)])
    }

    #[test]
    fn a_standard_btree_in_a_shipped_crate_is_found() {
        let keys = |name: &str| table("").replace("component.a", &format!("component.{name}"));
        let architecture = [keys("sake-node"), keys("shipped"), keys("tool"), keys("chosen"), keys("waiting"), keys("program")].concat();
        let node = "[dependencies]\n[target.'cfg(unix)'.dependencies]\nshipped.workspace = true\nchosen = { workspace = true, optional = true }\n[dev-dependencies]\ntool.workspace = true\n";
        let used = "use std::collections::{BTreeMap, VecDeque};\nfn f() -> alloc::collections::btree_set::IntoIter<u8> { todo() }\n";
        let files = [
            ("architecture.toml", architecture.as_str()),
            ("crates/sake-node/Cargo.toml", node),
            ("crates/shipped/Cargo.toml", "[package]\n"),
            ("crates/shipped/src/lib.rs", used),
            ("crates/shipped/build.rs", used),
            ("crates/tool/Cargo.toml", "[package]\n"),
            ("crates/tool/src/lib.rs", used),
            ("crates/chosen/Cargo.toml", "[package]\n"),
            ("crates/chosen/src/lib.rs", used),
            ("crates/waiting/Cargo.toml", "[package]\n"),
            ("crates/waiting/src/lib.rs", used),
            ("crates/program/Cargo.toml", "[package]\n"),
            ("crates/program/src/lib.rs", used),
            ("crates/program/src/main.rs", used),
        ];
        // 誰も使っていない部品 waiting は見る。実行ファイルの program と、試験だけが使う tool は見ない。
        let places = ["crates/waiting/src/lib.rs:1", "crates/waiting/src/lib.rs:2", "crates/shipped/src/lib.rs:1", "crates/shipped/src/lib.rs:2"];
        assert_eq!(found("shipped-btree", &files), places);
    }

    #[test]
    fn a_table_out_of_order_is_found() {
        let both = format!("{}{}", table("").replace("component.a", "component.z"), table(""));
        let root = "[workspace.dependencies]\nzip = \"1\"\nsake-z = { path = \"z\" }\nsake = { path = \"s\" }\n";
        let files = [("architecture.toml", &*both), ("Cargo.toml", root), ("crates/a/Cargo.toml", "[package]\n"), ("crates/z/Cargo.toml", "[package]\n")];
        assert_eq!(found("dependencies", &files), ["architecture.toml:10", "Cargo.toml:4"]);
    }

    #[test]
    fn a_dependency_outside_the_table_is_found_in_every_kind_of_section() {
        let manifest = "[dependencies]\nb.workspace = true\nc = \"1\"\n[target.'cfg(unix)'.dependencies]\nd = \"1\"\n[target.'cfg(unix)'.dependencies.e]\nversion = \"1\"\n[dev-dependencies]\nf = \"1\"\n";
        let files = [("architecture.toml", &*table("dependencies = [\"b\"]\n")), ("crates/a/Cargo.toml", manifest), ("crates/a/src/main.rs", ""), ("crates/z/Cargo.toml", "")];
        assert_eq!(found("dependencies", &files), ["crates/a/Cargo.toml:3", "crates/a/Cargo.toml:5", "crates/a/Cargo.toml:6", "crates/z/Cargo.toml:1", "crates/a/src/main.rs:1"]);
    }

    #[test]
    fn a_product_that_depends_on_a_test_only_crate_is_found() {
        let named = |name: &str, rows: &str| table(rows).replace("component.a", &format!("component.{name}"));
        let architecture = [
            named("product", "dependencies = [\"testing\"]\n"),
            named("testing", "test_only = true\n"),
            named("tool", "dependencies = [\"testing\"]\ntest_only = true\n"),
        ]
        .concat();
        let normal = "[dependencies]\ntesting.workspace = true\n";
        let files = [
            ("architecture.toml", architecture.as_str()),
            ("crates/product/Cargo.toml", normal),
            ("crates/testing/Cargo.toml", "[package]\n"),
            ("crates/tool/Cargo.toml", normal),
        ];
        assert_eq!(found("dependencies", &files), ["crates/product/Cargo.toml:2"]);
    }

    #[test]
    fn host_io_is_found_through_aliases_macros_methods_and_foreign_functions() {
        let text = "use std as p;\nfn f() { p::fs::read(1); }\nfn g() { println!(); }\nfn h(x: &X) -> bool { x.exists() }\nextern \"C\" { fn i(); }\n// std::fs\n";
        assert_eq!(in_lib("host-io", "", text), ["crates/a/src/lib.rs:2", "crates/a/src/lib.rs:3", "crates/a/src/lib.rs:4", "crates/a/src/lib.rs:5"]);
        assert_eq!(in_lib("host-io", "host_io = [\"src/lib.rs\", \"src/gone.rs\"]\nio_paths = []\n", "fn f() { std::fs::read(1); }"), ["architecture.toml:1"]);
    }

    #[test]
    fn real_time_and_mutable_globals_are_found_outside_their_files() {
        assert_eq!(in_lib("real-time", "", "use std::time::Instant;\n"), ["crates/a/src/lib.rs:1"]);
        assert_eq!(in_lib("real-time", "real_time = [\"src/lib.rs\"]\n", "use std::time::Instant;\n"), [""; 0]);
        let globals = "thread_local! { static A: u8 = 0; }\nstatic B:\n    Mutex<u8> = Mutex::new(0);\nstatic C: u8 = 0;\n";
        assert_eq!(in_lib("mutable-globals", "", globals), ["crates/a/src/lib.rs:1", "crates/a/src/lib.rs:2"]);
        assert_eq!(in_lib("mutable-globals", "thread_locals = [\"src/lib.rs\"]\n", globals), ["crates/a/src/lib.rs:2"]);
    }
}
