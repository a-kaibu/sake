//! lint の表: どの crate も同じ lint を拒否し、その場で黙らせない。

use crate::rules::ROOT_MANIFEST;
use crate::{Repo, Report, exceptions};

/// どのクレートでも拒否する lint。
const REQUIRED: [&str; 13] = [
    "unsafe_code = \"forbid\"",
    "missing_docs = \"deny\"",
    "unwrap_used = \"deny\"",
    "expect_used = \"deny\"",
    "panic = \"deny\"",
    "unreachable = \"deny\"",
    "todo = \"deny\"",
    "unimplemented = \"deny\"",
    "as_conversions = \"deny\"",
    "indexing_slicing = \"deny\"",
    "wildcard_enum_match_arm = \"deny\"",
    "match_wildcard_for_single_variants = \"deny\"",
    "all = { level = \"deny\", priority = -1 }",
];

pub fn required_lints(repo: &Repo, report: &mut Report) {
    let root = repo.text(ROOT_MANIFEST);
    let all: Vec<&str> = REQUIRED.iter().copied().chain(["arithmetic_side_effects = \"deny\""]).collect();
    for lint in &all {
        if !root.contains(lint) {
            report.add(ROOT_MANIFEST, 1, format!("ワークスペースの lint に `{lint}` が無い"));
        }
    }
    // 自分の表を持つ crate は、docs/exceptions.toml の例外が外した lint の他は全てを持つ。
    let ledger = exceptions::exceptions(repo, report);
    for (path, text) in repo.under("crates/", "/Cargo.toml") {
        let exception = exceptions::find(&ledger, "required-lints", path);
        if text.contains("[lints]\nworkspace = true") {
            if exception.is_some() {
                report.add(path, 1, "ワークスペースの表を使っているのに docs/exceptions.toml に例外がある (消す)");
            }
            continue;
        }
        let Some(exception) = exception else {
            report.add(path, 1, "`[lints] workspace = true` が無く、docs/exceptions.toml にも例外が無い");
            continue;
        };
        for lint in &all {
            let name = lint.split(' ').next().unwrap_or("");
            let omitted = exception.omits.iter().any(|omit| omit == name);
            match (text.contains(lint), omitted) {
                (false, false) => report.add(path, 1, format!("lint の表に `{lint}` が無い (例外が外したのは {:?} だけ)", exception.omits)),
                (true, true) => report.add(path, 1, format!("`{name}` は表にあるのに例外が外している (例外から消す)")),
                (true, false) | (false, true) => {}
            }
        }
    }
}


pub(crate) fn rust_files(repo: &Repo) -> impl Iterator<Item = (&str, &str)> {
    repo.under("crates/", ".rs").chain(repo.under("checks/", ".rs")).chain(repo.under("fuzz/", ".rs"))
}

pub fn no_local_allow(repo: &Repo, report: &mut Report) {
    let words = [["#[al", "low("].concat(), ["#![al", "low("].concat(), ["#[ex", "pect("].concat(), ["#![ex", "pect("].concat()];
    for (path, text) in rust_files(repo) {
        for (at, line) in text.lines().enumerate() {
            if words.iter().any(|word| line.contains(word.as_str())) {
                report.add(path, at.saturating_add(1), "lint をその場で黙らせない。コードを直す");
            }
        }
    }
}
