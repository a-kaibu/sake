//! ホストの I/O、実時間、可変な大域の状態に触れてよいファイル。

use super::graph::module_path;
use super::{ARCHITECTURE, Component, components, sources};
use crate::syntax::{self, Global};
use crate::{Repo, Report};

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
pub(super) fn touches(repo: &Repo, path: &str, patterns: &[&str], macros: &[&str], methods: &[&str], foreign: bool, report: &mut Report) -> Vec<(usize, String)> {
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
