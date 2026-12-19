//! 構成表 (architecture.toml) と実際の crate の照合。ARCH の番号の規則。
//!
//! 型と可視性と Cargo の依存で防げるものはそちらで防ぐ。ここでは、言語の仕組みでは表せない
//! 「どの crate が何に触れてよいか」を表から確かめる。

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::syntax::Global;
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
    /// std の外でホストに触れる道筋 (sake-node の `crate::imports` など)。host_io のファイルだけが使う。
    pub io_paths: Vec<String>,
    pub real_time: Vec<String>,
    /// thread_local! を持ってよいファイル。
    pub thread_locals: Vec<String>,
    /// プロセスの全体で共有する可変な static を持ってよいファイル。
    pub process_globals: Vec<String>,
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

/// ホストの I/O に触れる道筋 (別名を解いた道筋の、区切りごとの前置き)。プロセスの状態
/// (panic の hook、ホストのアロケータ、OS ごとの拡張、作業ディレクトリからの絶対パス) も含む。
pub const HOST_IO: [&str; 18] = [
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
pub const HOST_IO_MACROS: [&str; 7] = ["print", "println", "eprint", "eprintln", "dbg", "is_x86_feature_detected", "is_aarch64_feature_detected"];

/// ファイルの系に問い合わせる `Path` のメソッド (std::fs を名指ししないで I/O になる)。
pub const HOST_IO_METHODS: [&str; 10] = ["exists", "try_exists", "is_file", "is_dir", "is_symlink", "metadata", "symlink_metadata", "canonicalize", "read_dir", "read_link"];

/// 実時間を読む道筋。
pub const REAL_TIME: [&str; 2] = ["std::time", "std::thread::sleep"];

/// 道筋 `patterns` (と、マクロ `macros`、メソッド `methods`、`foreign` なら外の関数の宣言) に触れる所。行と、触れたもの。
fn touches(path: &str, text: &str, patterns: &[&str], macros: &[&str], methods: &[&str], foreign: bool, report: &mut Report) -> Vec<(usize, String)> {
    let Some(facts) = syntax::facts(path, text, report) else { return Vec::new() };
    let mut found: Vec<(usize, String)> = facts.paths.into_iter().filter(|(_, used)| patterns.iter().any(|pattern| syntax::reaches(used, pattern))).collect();
    found.extend(facts.macros.into_iter().filter(|(_, name)| name.rsplit("::").next().is_some_and(|last| macros.contains(&last))).map(|(line, name)| (line, format!("{name}!"))));
    found.extend(facts.methods.into_iter().filter(|(_, name)| methods.contains(&name.as_str())).map(|(line, name)| (line, format!(".{name}()"))));
    if foreign {
        found.extend(facts.foreign.into_iter().map(|line| (line, "extern { .. } (外の関数)".to_owned())));
    }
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
                // 外の関数を宣言するモジュールは、それを包む道筋として io_paths に載る (他のファイルが包みを
                // 通して I/O に触れるのを、ARCH002 が見つけられるように)。
                let declares = syntax::facts(path, text, report).is_some_and(|facts| !facts.foreign.is_empty());
                let module = module_path(&relative);
                if declares && !module.as_ref().is_some_and(|module| component.io_paths.contains(module)) {
                    report.add(path, 1, format!("外の関数を宣言するモジュール {module:?} が {} の io_paths {:?} に無い", component.name, component.io_paths));
                }
                continue;
            }
            let patterns: Vec<&str> = HOST_IO.iter().copied().chain(component.io_paths.iter().map(String::as_str)).collect();
            for (line, found) in touches(path, text, &patterns, &HOST_IO_MACROS, &HOST_IO_METHODS, true, report) {
                report.add(path, line, format!("`{found}`: {} でホストの I/O に触れてよいのは {:?} だけ", component.name, component.host_io));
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

/// ARCH003: 実時間は real_time に書いたファイルだけ。他は kome の仮想時計を使う。
pub fn real_time(repo: &Repo, report: &mut Report) {
    for component in components(repo, report) {
        listed_files_exist(repo, &component, &component.real_time, "real_time", report);
        for (relative, path, text) in sources(repo, &component) {
            if component.real_time.contains(&relative) {
                continue;
            }
            for (line, found) in touches(path, text, &REAL_TIME, &[], &[], false, report) {
                report.add(path, line, format!("`{found}`: {} で実時間を読んでよいのは {:?} だけ", component.name, component.real_time));
            }
        }
    }
}

/// ARCH004: 可変な大域の状態は、表の thread_locals (thread_local!) と process_globals (static) の
/// ファイルだけが持つ。他は状態を値として引数で渡す。
pub fn mutable_globals(repo: &Repo, report: &mut Report) {
    for component in components(repo, report) {
        listed_files_exist(repo, &component, &component.thread_locals, "thread_locals", report);
        listed_files_exist(repo, &component, &component.process_globals, "process_globals", report);
        for (relative, path, text) in sources(repo, &component) {
            for (line, kind) in syntax::facts(path, text, report).map(|facts| facts.globals).unwrap_or_default() {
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

/// 一時ディレクトリを作ってよい唯一のファイル (並べて走る試験が重ならない名前を取る)。
pub const SCRATCH_RS: &str = "crates/sake-harness/src/scratch.rs";

/// プロセスの全体を変える環境の書き換え (並べて走る試験が互いに見る)。
pub const PROCESS_WIDE: [&str; 3] = ["std::env::set_current_dir", "std::env::set_var", "std::env::remove_var"];

/// 試験とホストの道具を含む、ワークスペースの全ての Rust のファイル。
fn every_rust_file(repo: &Repo) -> impl Iterator<Item = (&str, &str)> {
    ["crates/", "checks/", "fuzz/"].into_iter().flat_map(move |root| repo.under(root, ".rs"))
}

/// crate の試験・ベンチ・例 (src/ と build.rs の外) か。
fn outside_sources(path: &str) -> bool {
    let rest = path.strip_prefix("crates/").and_then(|rest| rest.split_once('/')).map_or(path, |(_, rest)| rest);
    !rest.starts_with("src/") && rest != "build.rs"
}

/// ARCH006: 試験は並べて走っても互いを壊さない。一時ディレクトリは [`SCRATCH_RS`] の Scratch だけが
/// 作り、作業ディレクトリと環境変数を書き換えず、試験のファイルはプロセスで共有する可変な static を
/// 持たない (src/ の中は ARCH004 が見る)。
pub fn test_isolation(repo: &Repo, report: &mut Report) {
    if !repo.has(SCRATCH_RS) {
        report.add(SCRATCH_RS, 1, "試験の一時ディレクトリ (Scratch) が無い".to_owned());
    }
    for (path, text) in every_rust_file(repo) {
        let Some(facts) = syntax::facts(path, text, report) else { continue };
        for (line, used) in &facts.paths {
            if path != SCRATCH_RS && syntax::reaches(used, "std::env::temp_dir") {
                report.add(path, *line, format!("`{used}`: 一時ディレクトリは sake_harness::Scratch で作る (決まった名前は並べて走る試験が消し合う)"));
            }
            if let Some(pattern) = PROCESS_WIDE.iter().find(|pattern| syntax::reaches(used, pattern)) {
                report.add(path, *line, format!("`{used}`: {pattern} はプロセスの全体を変える。値を引数・Command::env・current_dir で渡す"));
            }
        }
        if outside_sources(path) {
            for (line, _) in facts.globals.iter().filter(|(_, kind)| *kind == Global::Process) {
                report.add(path, *line, "試験がプロセスで共有する可変な static を持つ: 値は試験の中で作って引数で渡す".to_owned());
            }
        }
    }
}

/// 順序が実行ごとに変わる (種が乱数の) 入れ物と、版で変わりうるハッシュ。
pub const NONDETERMINISTIC: [&str; 6] =
    ["std::collections::HashMap", "std::collections::HashSet", "std::collections::hash_map", "std::collections::hash_set", "std::hash::RandomState", "std::hash::DefaultHasher"];

/// ARCH007: どの crate も、試験も、実行ごとに順序の変わる入れ物を使わない (BTreeMap・BTreeSet・Vec を使う)。
pub fn determinism(repo: &Repo, report: &mut Report) {
    for (path, text) in every_rust_file(repo) {
        for (line, found) in touches(path, text, &NONDETERMINISTIC, &[], &[], false, report) {
            report.add(path, line, format!("`{found}`: 種が乱数のハッシュは実行ごとに順序が変わる。BTreeMap・BTreeSet を使う"));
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
        let normalized = manifest.replace("\r\n", "\n");
        let inherits = normalized.contains("[lints]\nworkspace = true") && workspace_forbids;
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
    repo.append("crates/sake-node/Cargo.toml", "[target.'cfg(unix)'.dependencies]\nsake-testkit.workspace = true");
}

/// 自己試験: sake-testkit に表に無い依存を足し、lockfile もその形に合わせる。
fn unlisted_testkit_dependency(repo: &mut crate::Repo) {
    repo.append(crate::rules::TESTKIT_MANIFEST, "[dependencies]\nsha2.workspace = true");
    repo.edit("Cargo.lock", |text| {
        text.replace(
            "name = \"sake-testkit\"\nversion = \"0.1.0\"\ndependencies = [\n \"sake-guestbuild\",\n]",
            "name = \"sake-testkit\"\nversion = \"0.1.0\"\ndependencies = [\n \"sake-guestbuild\",\n \"sha2\",\n]",
        )
    });
}

/// 自己試験: 表に無い依存を足す・表に無い crate を作る・表の component を余らせる。
pub(crate) const DEPENDENCY_BREAKS: [fn(&mut crate::Repo); 9] = [
    |repo| repo.edit(crate::rules::CPU_MANIFEST, |text| text.replace("[dependencies]\n", "[dependencies]\nproptest.workspace = true\n")),
    |repo| repo.edit(crate::rules::SAKE_MANIFEST, |text| text.replace("[dependencies]\n", "[dependencies]\nobject.workspace = true\n")),
    |repo| repo.append(crate::rules::SAKE_MANIFEST, "[dependencies.object]\nworkspace = true"),
    |repo| repo.append(crate::rules::SAKE_MANIFEST, "[target.'cfg(unix)'.dependencies]\nsake-testkit.workspace = true"),
    |repo| repo.edit(crate::rules::SAKE_MANIFEST, |text| text.replace("[dependencies]\n", "[dependencies]\nsake-testkit.workspace = true\n")),
    unlisted_testkit_dependency,
    |repo| repo.append("crates/kome-glue/Cargo.toml", "[package]\nname = \"x\""),
    |repo| repo.append(ARCHITECTURE, "[component.ghost]\nabout = \"crate の無い component\"\ndependencies = []\nunsafe = false\nhost_io = []\nio_paths = []\nreal_time = []\nthread_locals = []\nprocess_globals = []"),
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
    repo.append(crate::rules::VM_RS, "mod leaked {\n    use std::io::*;\n}\n");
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
pub(crate) const GLOBAL_BREAKS: [fn(&mut Repo); 11] = [
    // thread_local! を表に無いファイルに置く (thread_locals を持つ component でも)。
    |repo| repo.append("crates/sake-node/src/host.rs", "thread_local! { static SEEN: core::cell::Cell<u32> = const { core::cell::Cell::new(0) }; }"),
    // thread_locals のファイルに、プロセスで共有する static を置く。
    |repo| repo.append("crates/sake-node/src/exports.rs", "static CALLS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);"),
    // 表が許すファイルを消す。
    |repo| repo.edit(ARCHITECTURE, |text| text.replace("thread_locals = [\"src/engine.rs\", \"src/exports.rs\"]", "thread_locals = [\"src/engine.rs\"]")),
    |repo| repo.edit(ARCHITECTURE, |text| text.replace("process_globals = [\"src/alloc.rs\"]", "process_globals = [\"src/gone.rs\"]")),
    |repo| repo.append("crates/sake/src/run.rs", "static mut COUNT: u32 = 0;"),
    |repo| repo.append("crates/sake-cpu/src/exec.rs", "static SEEN: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);"),
    |repo| repo.append("crates/sake/src/win/mod.rs", "thread_local! { static X: u32 = 0; }"),
    static_type_next_line,
    aliased_atomic,
    type_alias_cell,
    nested_static,
];

/// 自己試験: `Path` のメソッドでファイルの有無を問う (std::fs を名指ししない)。
pub(crate) fn path_query(repo: &mut Repo) {
    repo.append(crate::rules::VM_RS, "fn seen(path: &str) -> bool { std::path::Path::new(path).exists() }\n");
}

/// 自己試験: unsafe = false の crate が unsafe を書く (禁じた表も外す)。
pub(crate) fn unsafe_in_sake(repo: &mut Repo) {
    repo.edit(crate::rules::SAKE_MANIFEST, |text| text.replace("[lints]\nworkspace = true\n", ""));
    repo.append("crates/sake/src/mem.rs", &["fn raw() { uns", "afe {} }"].concat());
}

/// 自己試験: 外の関数を宣言して呼ぶ。
pub(crate) fn foreign_import(repo: &mut Repo) {
    repo.append("crates/sake-prof/src/report.rs", "unsafe extern \"C\" { fn host_now() -> u64; }\n");
}

/// 自己試験: 包み (io_paths) を表に無いファイルから使う。
pub(crate) fn wrapped_io(repo: &mut Repo) {
    repo.append("crates/sake-node/src/exports.rs", "fn when() -> u64 { crate::imports::now() }\n");
}

/// 自己試験: panic の hook を差し替える (プロセスの全体の状態)。
pub(crate) fn panic_hook(repo: &mut Repo) {
    repo.append("crates/sake/src/run.rs", "fn quiet() { std::panic::set_hook(Box::new(|_| {})); }\n");
}

/// 自己試験: ホストの CPU を調べて振る舞いを変える。
pub(crate) fn cpu_probe(repo: &mut Repo) {
    repo.append("crates/sake-wasm/src/lib.rs", "fn wide() -> bool { std::arch::is_x86_feature_detected!(\"avx2\") }\n");
}

/// ARCH006 の壊し方。
pub(crate) const ISOLATION_BREAKS: [fn(&mut Repo); 7] = [
    // 試験が決まった名前の一時ディレクトリを使う。
    |repo| repo.append("crates/sake/tests/native.rs", "fn dir() -> std::path::PathBuf { std::env::temp_dir().join(\"sake-x\") }\n"),
    // 別名で一時ディレクトリを取る。
    |repo| repo.append("crates/sake-prof/tests/command.rs", "use std::env as host;\nfn dir() -> std::path::PathBuf { host::temp_dir() }\n"),
    // 作業ディレクトリを変える。
    |repo| repo.append("crates/sake/tests/trace.rs", "fn go() { std::env::set_current_dir(\"/\").unwrap(); }\n"),
    // 環境変数を変える (unsafe の中でも)。
    |repo| repo.append("checks/x86-oracle/tests/oracle.rs", "fn set() { unsafe { std::env::set_var(\"A\", \"1\") } }\n"),
    // 試験がプロセスで共有する数えを持つ。
    |repo| repo.append("crates/sake/tests/native_host.rs", "static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);\n"),
    // 試験の中の関数の中で一度だけ数える static。
    |repo| repo.append("crates/sake/tests/reclaim.rs", "fn whole() -> u64 { static STEPS: std::sync::OnceLock<u64> = std::sync::OnceLock::new(); *STEPS.get_or_init(|| 1) }\n"),
    // Scratch を消す (実装は lib.rs へ移し、決められたファイルには置かない)。
    |repo| {
        let scratch = repo.text(SCRATCH_RS).replace("//!", "//");
        repo.remove(SCRATCH_RS);
        repo.edit("crates/sake-harness/src/lib.rs", |text| format!("{}\n{}\n", text.replace("pub mod scratch;\npub use scratch::Scratch;\n", ""), scratch));
    },
];

/// ARCH007 の壊し方。
pub(crate) const DETERMINISM_BREAKS: [fn(&mut Repo); 5] = [
    |repo| repo.append("crates/sake/src/run.rs", "fn table() -> std::collections::HashMap<u32, u32> { std::collections::HashMap::new() }\n"),
    |repo| repo.append("crates/sake-ssa/src/lib.rs", "extern crate std;\nuse std::collections::HashSet as Seen;\nfn seen() -> Seen<u32> { Seen::new() }\n"),
    |repo| repo.append("crates/sake-lint/src/lib.rs", "fn state() -> std::hash::RandomState { std::hash::RandomState::new() }\n"),
    |repo| repo.append("crates/sake/tests/reclaim.rs", "use std::collections::*;\n"),
    |repo| repo.append("fuzz/fuzz_targets/decode.rs", "fn hash() -> std::hash::DefaultHasher { std::hash::DefaultHasher::new() }\n"),
];

/// ARCH002 の壊し方。
pub(crate) const HOST_IO_BREAKS: [fn(&mut Repo); 16] = [
    |repo| repo.append(crate::rules::VM_RS, &["fn leak() { let _ = std::", "fs::read(\"x\"); }"].concat()),
    |repo| repo.append(crate::rules::VM_RS, &["use std::{f", "s, io};"].concat()),
    |repo| repo.append("crates/sake-cpu/src/exec.rs", &["extern crate std;\nfn out() { let _ = std::io::std", "out(); }"].concat()),
    |repo| repo.edit(ARCHITECTURE, |text| text.replace("host_io = [\"build.rs\", \"src/host/native.rs\", \"src/main.rs\"]", "host_io = [\"build.rs\", \"src/main.rs\"]")),
    printing, aliased_std, extern_std, inside_macro, glob_io,
    path_query, foreign_import, wrapped_io, panic_hook, cpu_probe,
    // 外の関数を宣言するモジュールを io_paths から外す。
    |repo| repo.edit(ARCHITECTURE, |text| text.replace("io_paths = [\"crate::imports\"]", "io_paths = []")),
    // host.rs が包み (crate::imports) を使うのは、表が host_io に書いているから。
    |repo| repo.edit(ARCHITECTURE, |text| text.replace("host_io = [\"src/engine.rs\", \"src/host.rs\", \"src/imports.rs\", \"tests/node.rs\"]", "host_io = [\"src/engine.rs\", \"src/imports.rs\", \"tests/node.rs\"]")),
];

/// ARCH003 の壊し方。
pub(crate) const REAL_TIME_BREAKS: [fn(&mut Repo); 5] = [
    |repo| repo.append("crates/sake/src/run.rs", &["fn now() { let _ = std::time::Ins", "tant::now(); }"].concat()),
    |repo| repo.append("crates/sake/src/run.rs", &["mod leaked {\n    use std::{ti", "me::Instant};\n}\n"].concat()),
    |repo| repo.append("crates/sake/src/run.rs", &["mod leaked {\n    use std::{\n        collections::BTreeMap,\n        ti", "me::{Duration as D, Instant},\n    };\n}\n"].concat()),
    |repo| repo.edit(ARCHITECTURE, |text| text.replace("real_time = [\"src/host/native.rs\"]", "real_time = [\"src/host/gone.rs\"]")),
    aliased_time,
];
