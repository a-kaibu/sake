//! 不変条件の台帳 (docs/invariants.toml)。

use std::collections::BTreeSet;

use crate::{Repo, Report};

pub const INVARIANTS: &str = "docs/invariants.toml";
const PROOFS_RS: &str = "crates/sake-cpu/src/proofs.rs";

#[derive(Debug, Default)]
struct Entry {
    line: usize,
    id: String,
    owner: String,
    statement: String,
    tests: Vec<String>,
    proofs: Vec<String>,
    shown: String,
    not_shown: String,
}

fn list(value: &str) -> Vec<String> {
    value
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|item| item.trim().trim_matches('"').to_owned())
        .filter(|item| !item.is_empty())
        .collect()
}

fn entries(repo: &Repo, report: &mut Report) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    let mut pending: Option<(String, String)> = None;
    for (at, raw) in repo.text(INVARIANTS).lines().enumerate() {
        let line_no = at.saturating_add(1);
        let line = raw.trim();
        let (key, value) = if let Some((key, mut value)) = pending.take() {
            value.push_str(line);
            if !line.ends_with(']') {
                pending = Some((key, value));
                continue;
            }
            (key, value)
        } else {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line == "[[invariant]]" {
                out.push(Entry { line: line_no, ..Entry::default() });
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                report.add(INVARIANTS, line_no, "読めない行 (`key = value` でない)");
                continue;
            };
            let (key, value) = (key.trim().to_owned(), value.trim().to_owned());
            if value.starts_with('[') && !value.ends_with(']') {
                pending = Some((key, value));
                continue;
            }
            (key, value)
        };
        let Some(entry) = out.last_mut() else {
            report.add(INVARIANTS, line_no, "[[invariant]] の外の項目");
            continue;
        };
        let text = value.trim_matches('"').to_owned();
        match key.as_str() {
            "id" => entry.id = text,
            "owner" => entry.owner = text,
            "statement" => entry.statement = text,
            "types" => {}
            "tests" => entry.tests = list(&value),
            "proofs" => entry.proofs = list(&value),
            "shown" => entry.shown = text,
            "not_shown" => entry.not_shown = text,
            other => report.add(INVARIANTS, line_no, format!("知らない項目 `{other}`")),
        }
    }
    out
}

/// `path` に `fn name` が定義されているか。
fn defines(repo: &Repo, path: &str, name: &str) -> bool {
    repo.text(path).lines().any(|line| {
        let trimmed = line.trim_start();
        ["fn ", "pub fn "].iter().any(|prefix| {
            trimmed.strip_prefix(prefix).is_some_and(|rest| rest.split(['(', '<']).next() == Some(name))
        })
    })
}

/// 台帳の各項目が、一つずつの識別子、実在する持ち主・試験・証明、示したことと示していないことを持つ。
pub fn invariants(repo: &Repo, report: &mut Report) {
    let all = entries(repo, report);
    if all.is_empty() {
        report.add(INVARIANTS, 1, "不変条件が一つも無い");
    }
    let mut ids = BTreeSet::new();
    for entry in &all {
        let at = entry.line;
        if entry.id.is_empty() || !ids.insert(entry.id.clone()) {
            report.add(INVARIANTS, at, format!("識別子 `{}` が空か、二つある", entry.id));
        }
        if entry.statement.is_empty() || entry.shown.is_empty() || entry.not_shown.is_empty() {
            report.add(INVARIANTS, at, format!("{}: statement・shown・not_shown を書く", entry.id));
        }
        if !repo.has(&entry.owner) {
            report.add(INVARIANTS, at, format!("{}: 持ち主 `{}` が無い", entry.id, entry.owner));
        }
        if entry.tests.is_empty() && entry.proofs.is_empty() {
            report.add(INVARIANTS, at, format!("{}: 試験も証明も無い", entry.id));
        }
        for test in &entry.tests {
            let Some((path, name)) = test.split_once("::") else {
                report.add(INVARIANTS, at, format!("{}: `{test}` は `ファイル::関数名` でない", entry.id));
                continue;
            };
            if !defines(repo, path, name) {
                report.add(INVARIANTS, at, format!("{}: {path} に fn {name} が無い", entry.id));
            }
        }
        for proof in &entry.proofs {
            if !defines(repo, PROOFS_RS, proof) {
                report.add(INVARIANTS, at, format!("{}: {PROOFS_RS} に証明 {proof} が無い", entry.id));
            }
        }
    }
}
