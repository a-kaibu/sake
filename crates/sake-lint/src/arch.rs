//! 構成表 (architecture.toml) と実際の crate の照合。ARCH の番号の規則。
//!
//! 型と可視性と Cargo の依存で防げるものはそちらで防ぐ。ここでは、言語の仕組みでは表せない
//! 「どの crate が何に触れてよいか」を表から確かめる。

use crate::values::list;
use crate::{Repo, Report};

pub const ARCHITECTURE: &str = "architecture.toml";

/// 表の一つの component。
#[derive(Debug, Default)]
pub struct Component {
    pub name: String,
    /// 表の中の `[component.NAME]` の行 (1 始まり)。
    pub line: usize,
    pub dependencies: Vec<String>,
    pub unsafe_allowed: Option<bool>,
    pub host_io: Vec<String>,
    pub real_time: Vec<String>,
    pub mutable_globals: Option<bool>,
}

impl Component {
    pub fn root(&self) -> String {
        format!("crates/{}/", self.name)
    }
}

/// 表を読む。読めない行は report に出す。
pub fn components(repo: &Repo, report: &mut Report) -> Vec<Component> {
    let mut out: Vec<Component> = Vec::new();
    for (at, raw) in repo.text(ARCHITECTURE).lines().enumerate() {
        let line_no = at.saturating_add(1);
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix("[component.").and_then(|rest| rest.strip_suffix(']')) {
            out.push(Component { name: name.to_owned(), line: line_no, ..Component::default() });
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            report.add(ARCHITECTURE, line_no, "読めない行 (`key = value` でない)");
            continue;
        };
        let Some(current) = out.last_mut() else {
            report.add(ARCHITECTURE, line_no, "[component.NAME] の外の項目");
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "about" => {}
            "dependencies" => current.dependencies = list(value),
            "host_io" => current.host_io = list(value),
            "real_time" => current.real_time = list(value),
            "unsafe" => current.unsafe_allowed = boolean(value),
            "mutable_globals" => current.mutable_globals = boolean(value),
            other => report.add(ARCHITECTURE, line_no, format!("知らない項目 `{other}`")),
        }
    }
    for component in &out {
        if component.unsafe_allowed.is_none() || component.mutable_globals.is_none() {
            report.add(ARCHITECTURE, component.line, format!("{}: unsafe と mutable_globals を true か false で書く", component.name));
        }
    }
    out
}

fn boolean(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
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

/// `use` の木を広げた道筋 (行番号は `use` の始まりの行)。`use std::{fs, time::Instant};` は
/// `std::fs` と `std::time::Instant` になる (道筋の中の空白と改行は除く)。
pub fn used_paths(text: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut pending: Option<(usize, String)> = None;
    for (line, code) in code_lines(text) {
        let trimmed = code.trim_start();
        // 空白を除く前に ` as ` を印に変える (`Hasher` の中の as と区別する)。
        let squeeze = |part: &str| part.replace(" as ", "@").split_whitespace().collect::<String>();
        let (at, tree) = match pending.take() {
            Some((at, mut tree)) => {
                tree.push_str(&squeeze(trimmed));
                (at, tree)
            }
            None => match ["use ", "pub use ", "pub(crate) use ", "pub(super) use "].iter().find_map(|prefix| trimmed.strip_prefix(prefix)) {
                Some(rest) => (line, squeeze(rest)),
                None => continue,
            },
        };
        match tree.split_once(';') {
            Some((whole, _)) => expand("", whole, &mut |path| found.push((at, path))),
            None => pending = Some((at, tree)),
        }
    }
    found
}

/// `prefix` の後の `tree` (`a::b`、`a::{b, c::d}`、`a@b` (`a as b`)) を広げる。
fn expand(prefix: &str, tree: &str, out: &mut dyn FnMut(String)) {
    let tree = tree.trim_start_matches("::");
    match tree.find('{') {
        Some(open) if tree.ends_with('}') => {
            let head = format!("{prefix}{}", tree.get(..open).unwrap_or(""));
            let inner = tree.get(open.saturating_add(1)..tree.len().saturating_sub(1)).unwrap_or("");
            let mut depth = 0usize;
            let mut from = 0usize;
            for (at, c) in inner.char_indices() {
                match c {
                    '{' => depth = depth.saturating_add(1),
                    '}' => depth = depth.saturating_sub(1),
                    ',' if depth == 0 => {
                        expand(&head, inner.get(from..at).unwrap_or(""), out);
                        from = at.saturating_add(1);
                    }
                    _ => {}
                }
            }
            expand(&head, inner.get(from..).unwrap_or(""), out);
        }
        Some(_) | None if tree.is_empty() => {}
        Some(_) | None => {
            let path = tree.split('@').next().unwrap_or(tree);
            let path = if path == "self" { prefix.trim_end_matches("::").to_owned() } else { format!("{prefix}{path}") };
            out(path);
        }
    }
}

/// 行と、use の木を広げた道筋。ホストの I/O と実時間の書き方は、どちらにも探す。
fn facts(text: &str) -> impl Iterator<Item = (usize, String)> + '_ {
    code_lines(text).chain(used_paths(text))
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

/// ホストの I/O に触れる書き方。
pub const HOST_IO: [&str; 9] =
    ["std::fs", "std::net", "std::process", "std::env", "std::thread", "io::stdout", "io::stderr", "io::stdin", "File::"];

/// 実時間を読む書き方。
pub const REAL_TIME: [&str; 4] = ["std::time", "SystemTime", "thread::sleep", "UNIX_EPOCH"];

/// 可変な大域の状態を作る書き方。
pub fn mutable_global(code: &str) -> bool {
    let trimmed = code.trim_start().trim_start_matches("pub ").trim_start_matches("pub(crate) ");
    if trimmed.starts_with("static mut ") || code.contains("thread_local!") {
        return true;
    }
    trimmed.starts_with("static ")
        && ["Mutex", "RwLock", "Cell<", "RefCell", "Atomic", "OnceLock", "LazyLock", "OnceCell"]
            .iter()
            .any(|kind| code.contains(kind))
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
            for (line, code) in facts(text) {
                if let Some(found) = HOST_IO.iter().find(|pattern| code.contains(*pattern)) {
                    report.add(path, line, format!("`{found}`: {} でホストの I/O に触れてよいのは {:?} だけ", component.name, component.host_io));
                }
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
            for (line, code) in facts(text) {
                if let Some(found) = REAL_TIME.iter().find(|pattern| code.contains(*pattern)) {
                    report.add(path, line, format!("`{found}`: {} で実時間を読んでよいのは {:?} だけ", component.name, component.real_time));
                }
            }
        }
    }
}

/// ARCH004: 可変な大域の状態を持たない (表が許した component を除く)。
pub fn mutable_globals(repo: &Repo, report: &mut Report) {
    for component in components(repo, report) {
        if component.mutable_globals == Some(true) {
            continue;
        }
        for (_, path, text) in sources(repo, &component) {
            for (line, code) in code_lines(text) {
                if mutable_global(&code) {
                    report.add(path, line, format!("可変な大域の状態: {} は mutable_globals = false", component.name));
                }
            }
        }
    }
}

/// ARCH005: unsafe = false の component は unsafe を禁じた lint の表を使い、unsafe を書かない。
pub fn unsafe_code(repo: &Repo, report: &mut Report) {
    let workspace_forbids = repo.text("Cargo.toml").contains("unsafe_code = \"forbid\"");
    for component in components(repo, report) {
        if component.unsafe_allowed != Some(false) {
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
            for (line, code) in code_lines(text) {
                if code.split(|c: char| !c.is_alphanumeric() && c != '_').any(|word| word == "unsafe") {
                    report.add(path, line, format!("unsafe: {} は unsafe = false", component.name));
                }
            }
        }
    }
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
    |repo| repo.append(ARCHITECTURE, "[component.ghost]\ndependencies = []\nunsafe = false\nmutable_globals = false"),
    target_dependency,
];
