//! 構成表 (architecture.toml) と実際の crate の照合。ARCH の番号の規則。
//!
//! 型と可視性と Cargo の依存で防げるものはそちらで防ぐ。ここでは、言語の仕組みでは表せない
//! 「どの crate が何に触れてよいか」を表から確かめる。

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::{Repo, Report, syntax};

pub const ARCHITECTURE: &str = "architecture.toml";

/// 表の一つの component。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    /// `[component.NAME]` の NAME。読んだ後に埋める。
    #[serde(skip)]
    pub name: String,
    /// 表の中の `[component.NAME]` の行 (1 始まり)。読んだ後に埋める。
    #[serde(skip)]
    pub line: usize,
    /// 何をする component か (人が読むための文。lint は照合しない)。
    #[serde(rename = "about")]
    _about: String,
    pub dependencies: Vec<String>,
    #[serde(rename = "unsafe")]
    pub unsafe_allowed: bool,
    pub host_io: Vec<String>,
    pub real_time: Vec<String>,
    pub mutable_globals: bool,
}

impl Component {
    pub fn root(&self) -> String {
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
pub fn components(repo: &Repo, report: &mut Report) -> Vec<Component> {
    let Some(table) = doc::load::<Table>(repo, ARCHITECTURE, report) else { return Vec::new() };
    let mut out: Vec<Component> =
        table.value.component.iter().map(|(name, entry)| Component { name: name.clone(), line: table.line(entry), ..entry.get_ref().clone() }).collect();
    out.sort_by_key(|component| component.line);
    out
}

/// component の Rust のファイル (src/ 以下と build.rs)。パスは crate からの相対。
pub fn sources<'a>(repo: &'a Repo, component: &Component) -> Vec<(String, &'a str, &'a str)> {
    let root = component.root();
    repo.under("crates/", ".rs")
        .filter_map(|(path, text)| {
            let relative = path.strip_prefix(root.as_str())?;
            (relative.starts_with("src/") || relative == "build.rs").then(|| (relative.to_owned(), path, text))
        })
        .collect()
}

/// コメントと文字列の中身を除いた行 (行番号は 1 始まり)。
pub fn code_lines(text: &str) -> impl Iterator<Item = (usize, String)> + '_ {
    text.lines().enumerate().map(|(at, line)| (at.saturating_add(1), strip(line)))
}

/// `//` から後と、`"..."` の中身を落とす。
fn strip(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            match c {
                '\\' => {
                    chars.next();
                }
                '"' => {
                    in_string = false;
                    out.push('"');
                }
                _ => {}
            }
        } else if c == '"' {
            in_string = true;
            out.push('"');
        } else if c == '/' && chars.peek() == Some(&'/') {
            break;
        } else {
            out.push(c);
        }
    }
    out
}

/// この規則のファイル (重複の検出の自己試験が表を写す)。
pub(crate) const ARCH_RS: &str = "crates/sake-lint/src/arch.rs";

/// ホストの I/O に触れる道筋 (別名を解いた道筋の、区切りごとの前置き)。
pub const HOST_IO: [&str; 11] =
    ["std::fs", "std::net", "std::process", "std::env", "std::thread", "std::io::stdout", "std::io::stderr", "std::io::stdin", "std::io::Stdout", "std::io::Stderr", "std::io::Stdin"];

/// 標準出力・標準エラーへ書くマクロ。
pub const HOST_IO_MACROS: [&str; 5] = ["print", "println", "eprint", "eprintln", "dbg"];

/// 実時間を読む道筋。
pub const REAL_TIME: [&str; 2] = ["std::time", "std::thread::sleep"];

/// 道筋 `patterns` (と、マクロ `macros`) に触れる所。行と、触れた道筋。
fn touches(path: &str, text: &str, patterns: &[&str], macros: &[&str], report: &mut Report) -> Vec<(usize, String)> {
    let Some(facts) = syntax::facts(path, text, report) else { return Vec::new() };
    let mut found: Vec<(usize, String)> = facts.paths.into_iter().filter(|(_, used)| patterns.iter().any(|pattern| syntax::reaches(used, pattern))).collect();
    found.extend(facts.macros.into_iter().filter(|(_, name)| name.rsplit("::").next().is_some_and(|last| macros.contains(&last))).map(|(line, name)| (line, format!("{name}!"))));
    found.sort();
    found.dedup_by_key(|(line, _)| *line);
    found
}

/// ARCH001: 依存は表に書いたものだけ。どの crate も表にあり、表の component は全て実在する。
pub fn dependencies(repo: &Repo, report: &mut Report) {
    let components = components(repo, report);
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
            for (line, dep) in crate::rules::entries(text, section) {
                if !component.dependencies.contains(&dep) {
                    report.add(path, line, format!("[{section}] の `{dep}`: architecture.toml が許す依存は {:?} だけ", component.dependencies));
                }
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

/// ARCH002: ホストの I/O は host_io に書いたファイルだけ。
pub fn host_io(repo: &Repo, report: &mut Report) {
    for component in components(repo, report) {
        listed_files_exist(repo, &component, &component.host_io, "host_io", report);
        for (relative, path, text) in sources(repo, &component) {
            if component.host_io.contains(&relative) {
                continue;
            }
            for (line, found) in touches(path, text, &HOST_IO, &HOST_IO_MACROS, report) {
                report.add(path, line, format!("`{found}`: {} でホストの I/O に触れてよいのは {:?} だけ", component.name, component.host_io));
            }
        }
    }
}

/// ARCH003: 実時間は real_time に書いたファイルだけ。他は kome の仮想時計を使う。
pub fn real_time(repo: &Repo, report: &mut Report) {
    for component in components(repo, report) {
        listed_files_exist(repo, &component, &component.real_time, "real_time", report);
        for (relative, path, text) in sources(repo, &component) {
            if component.real_time.contains(&relative) {
                continue;
            }
            for (line, found) in touches(path, text, &REAL_TIME, &[], report) {
                report.add(path, line, format!("`{found}`: {} で実時間を読んでよいのは {:?} だけ", component.name, component.real_time));
            }
        }
    }
}

/// ARCH004: 可変な大域の状態を持たない (表が許した component を除く)。
pub fn mutable_globals(repo: &Repo, report: &mut Report) {
    for component in components(repo, report) {
        if component.mutable_globals {
            continue;
        }
        for (_, path, text) in sources(repo, &component) {
            for line in syntax::facts(path, text, report).map(|facts| facts.globals).unwrap_or_default() {
                report.add(path, line, format!("可変な大域の状態: {} は mutable_globals = false", component.name));
            }
        }
    }
}

/// ARCH005: unsafe = false の component は unsafe を禁じた lint の表を使い、unsafe を書かない。
pub fn unsafe_code(repo: &Repo, report: &mut Report) {
    let workspace_forbids = repo.text("Cargo.toml").contains("unsafe_code = \"forbid\"");
    for component in components(repo, report) {
        if component.unsafe_allowed {
            continue;
        }
        let manifest_path = format!("{}Cargo.toml", component.root());
        let manifest = repo.text(&manifest_path);
        let own = manifest.contains("unsafe_code = \"forbid\"");
        let inherits = manifest.contains("[lints]\nworkspace = true") && workspace_forbids;
        if !own && !inherits {
            report.add(&manifest_path, 1, format!("{}: unsafe = false なのに unsafe_code = \"forbid\" の表を使っていない", component.name));
        }
        for (_, path, text) in sources(repo, &component) {
            for line in unsafe_lines(path, text, report) {
                report.add(path, line, format!("unsafe: {} は unsafe = false", component.name));
            }
        }
    }
}

/// `unsafe` の語の行 (コメントと文字列の中は数えない。マクロの中は数える)。
pub fn unsafe_lines(path: &str, text: &str, report: &mut Report) -> Vec<usize> {
    let mut words = Vec::new();
    if let Some(stream) = syntax::tokens(path, text, report) {
        syntax::words(stream, &mut words);
    }
    let mut lines: Vec<usize> = words.into_iter().filter(|(_, word)| word == "unsafe").map(|(line, _)| line).collect();
    lines.dedup();
    lines
}

/// 自己試験: 特定の環境だけの依存に、表に無い crate を足す。
pub(crate) fn target_dependency(repo: &mut Repo) {
    repo.append("crates/sake-node/Cargo.toml", "[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"");
}

/// 自己試験: 表に無い依存を足す・表に無い crate を作る・表の component を余らせる。
pub(crate) const DEPENDENCY_BREAKS: [fn(&mut crate::Repo); 9] = [
    |repo| repo.append(crate::rules::CPU_MANIFEST, "[dependencies]\nkome.workspace = true"),
    |repo| repo.edit(crate::rules::SAKE_MANIFEST, |text| text.replace("[dependencies]\n", "[dependencies]\nlibc = \"0.2\"\n")),
    |repo| repo.append(crate::rules::SAKE_MANIFEST, "[dependencies.tokio]\nversion = \"1\""),
    |repo| repo.append(crate::rules::SAKE_MANIFEST, "[target.'cfg(unix)'.dependencies.libc]\nversion = \"0.2\""),
    |repo| repo.edit(crate::rules::SAKE_MANIFEST, |text| text.replace("[dependencies]\n", "[dependencies]\nsake-testkit.workspace = true\n")),
    |repo| repo.append(crate::rules::TESTKIT_MANIFEST, "[dependencies]\nsake.workspace = true"),
    |repo| repo.append("crates/kome-glue/Cargo.toml", "[package]\nname = \"x\""),
    |repo| repo.append(ARCHITECTURE, "[component.ghost]\nabout = \"crate の無い component\"\ndependencies = []\nunsafe = false\nhost_io = []\nreal_time = []\nmutable_globals = false"),
    target_dependency,
];

/// 自己試験: 標準出力へ書くマクロ (`println!`)。
pub(crate) fn printing(repo: &mut Repo) {
    repo.append(crate::rules::VM_RS, "fn say() { println!(\"x\"); }\n");
}

/// 自己試験: std を別名で use してからファイルを読む。
pub(crate) fn aliased_std(repo: &mut Repo) {
    repo.append(crate::rules::VM_RS, "use std as platform;\nfn leak() { let _ = platform::fs::read(\"x\"); }\n");
}

/// 自己試験: extern crate の別名で環境変数を読む。
pub(crate) fn extern_std(repo: &mut Repo) {
    repo.append(crate::rules::VM_RS, "extern crate std as base;\nfn leak() { let _ = base::env::args(); }\n");
}

/// 自己試験: マクロの引数の中でファイルを読む。
pub(crate) fn inside_macro(repo: &mut Repo) {
    repo.append(crate::rules::VM_RS, "fn leak() { let _ = vec![std::fs::read(\"x\")]; }\n");
}

/// 自己試験: glob で std::io の全てを持ち込む。
pub(crate) fn glob_io(repo: &mut Repo) {
    repo.append(crate::rules::VM_RS, "use std::io::*;\n");
}

/// 自己試験: std を別名で use してから実時間を読む。
pub(crate) fn aliased_time(repo: &mut Repo) {
    repo.append("crates/sake/src/run.rs", "use std as platform;\nfn now() { let _ = platform::time::Instant::now(); }\n");
}

/// 自己試験: 型を次の行に書いた static。
pub(crate) fn static_type_next_line(repo: &mut Repo) {
    repo.append("crates/sake-cpu/src/exec.rs", "static SEEN:\n    core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);\n");
}

/// 自己試験: 内部可変の型を別名で use した static。
pub(crate) fn aliased_atomic(repo: &mut Repo) {
    repo.append("crates/sake-cpu/src/exec.rs", "use core::sync::atomic::AtomicU32 as Counter;\nstatic SEEN: Counter = Counter::new(0);\n");
}

/// 自己試験: 内部可変の型を型の別名に包んだ static。
pub(crate) fn type_alias_cell(repo: &mut Repo) {
    repo.append("crates/sake-cpu/src/exec.rs", "type Slot = core::sync::atomic::AtomicU32;\ntype Slots = [Slot; 2];\nstatic SEEN: Slots = [Slot::new(0), Slot::new(0)];\n");
}

/// 自己試験: 関数の中の static mut。
pub(crate) fn nested_static(repo: &mut Repo) {
    repo.append("crates/sake/src/run.rs", "fn count() -> u32 { static mut COUNT: u32 = 0; 0 }\n");
}

/// ARCH004 の壊し方。
pub(crate) const GLOBAL_BREAKS: [fn(&mut Repo); 7] = [
    |repo| repo.append("crates/sake/src/run.rs", "static mut COUNT: u32 = 0;"),
    |repo| repo.append("crates/sake-cpu/src/exec.rs", "static SEEN: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);"),
    |repo| repo.append("crates/sake/src/win/mod.rs", "thread_local! { static X: u32 = 0; }"),
    static_type_next_line,
    aliased_atomic,
    type_alias_cell,
    nested_static,
];
