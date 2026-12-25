//! 不変条件の台帳 (docs/invariants.toml)。

use std::collections::BTreeSet;

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::{Repo, Report};

pub const INVARIANTS: &str = "docs/invariants.toml";
const PROOFS_RS: &str = "crates/sake-cpu/src/proofs.rs";

/// 台帳の一つの不変条件。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    owner: String,
    statement: String,
    /// 型や API で守っているもの (人が読むための文。lint は照合しない)。
    #[serde(rename = "types", default)]
    _types: Option<String>,
    #[serde(default)]
    tests: Vec<String>,
    #[serde(default)]
    proofs: Vec<String>,
    shown: String,
    not_shown: String,
}

/// 台帳の全体。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    #[serde(default)]
    invariant: Vec<Spanned<Entry>>,
}

/// 不変条件と、その見出しの行。
fn entries(repo: &Repo, report: &mut Report) -> Vec<(usize, Entry)> {
    let Some(ledger) = doc::load::<Ledger>(repo, INVARIANTS, report) else { return Vec::new() };
    ledger.value.invariant.iter().map(|entry| (ledger.line(entry), entry.get_ref().clone())).collect()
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
    for (at, entry) in &all {
        let at = *at;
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
            // 試験の識別 (`crate::binary module::name`、macro が作る試験も) は docs/tests.txt で引く。
            if test.contains(' ') {
                if !repo.text(crate::scope::TESTS_TXT).lines().any(|line| line == test) {
                    report.add(INVARIANTS, at, format!("{}: 試験 `{test}` が {} に無い", entry.id, crate::scope::TESTS_TXT));
                }
                continue;
            }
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
