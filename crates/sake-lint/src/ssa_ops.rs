//! Guest SSA が持ち上げない命令の台帳 (docs/ssa-ops.toml) は、crates/sake-ssa/src/support.rs の
//! `Unlifted` の種類と一対一で、どの行も欄が揃い、確かめる試験が docs/tests.txt に実在し、
//! 持ち上げる予定の段が docs/plan.md にある。

use std::collections::BTreeMap;

use crate::values::list;
use crate::{Repo, Report};

/// 持ち上げない命令の種類を決める所。
pub(crate) const SUPPORT_RS: &str = "crates/sake-ssa/src/support.rs";
/// 台帳。
pub(crate) const SSA_OPS: &str = "docs/ssa-ops.toml";
/// 段の表。
const PLAN: &str = "docs/plan.md";
/// どの段でも持ち上げない種類の `lift_in`。
const NEVER: &str = "持ち上げない";
/// 一つの行の欄。
const FIELDS: [&str; 5] = ["kind", "ops", "why", "lift_in", "verified"];

/// `pub enum Unlifted` の種類の名前と行。
fn kinds(text: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut inside = false;
    for (at, line) in text.lines().enumerate() {
        if line.starts_with("pub enum Unlifted {") {
            inside = true;
        } else if inside && line == "}" {
            break;
        } else if inside && let Some(name) = line.strip_prefix("    ").and_then(|rest| rest.strip_suffix(',')) {
            out.push((name.to_owned(), at.saturating_add(1)));
        }
    }
    out
}

/// 台帳の行: 始まりの行と、欄の名前から値 (引用符を外した文字列、または配列の元の文字列)。
fn rows(text: &str) -> Vec<(usize, BTreeMap<String, String>)> {
    let mut out: Vec<(usize, BTreeMap<String, String>)> = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if line == "[[unlifted]]" {
            out.push((at.saturating_add(1), BTreeMap::new()));
        } else if let (Some((key, value)), Some((_, row))) = (line.split_once(" = "), out.last_mut()) {
            row.insert(key.to_owned(), value.trim_matches('"').to_owned());
        }
    }
    out
}

/// 台帳が `Unlifted` と一対一で、欄・試験・段が揃う。
pub(crate) fn ssa_ledger(repo: &Repo, report: &mut Report) {
    let kinds = kinds(repo.text(SUPPORT_RS));
    if kinds.is_empty() {
        report.add(SUPPORT_RS, 1, "pub enum Unlifted の種類が読めない");
    }
    let tests: Vec<&str> = repo.text(crate::scope::TESTS_TXT).lines().collect();
    let plan = repo.text(PLAN);
    let mut listed: BTreeMap<String, usize> = BTreeMap::new();
    for (at, row) in rows(repo.text(SSA_OPS)) {
        for field in FIELDS {
            if row.get(field).is_none_or(|value| value.trim().is_empty() || value == "[]") {
                report.add(SSA_OPS, at, format!("欄 {field} が無いか空"));
            }
        }
        let kind = row.get("kind").cloned().unwrap_or_default();
        if let Some(first) = listed.insert(kind.clone(), at) {
            report.add(SSA_OPS, at, format!("種類 {kind} が {first} 行目と二度並ぶ"));
        }
        if !kinds.iter().any(|(name, _)| *name == kind) {
            report.add(SSA_OPS, at, format!("種類 {kind} が {SUPPORT_RS} の Unlifted に無い"));
        }
        for test in list(row.get("verified").map_or("", String::as_str)) {
            if !tests.contains(&test.as_str()) {
                report.add(SSA_OPS, at, format!("verified の試験「{test}」が {} に無い", crate::scope::TESTS_TXT));
            }
        }
        let stage = row.get("lift_in").map_or("", String::as_str);
        if stage != NEVER && !plan.contains(&format!("| {stage} ")) && !plan.contains(&format!("## {stage}. ")) {
            report.add(SSA_OPS, at, format!("lift_in の段「{stage}」が {PLAN} に無い (どの段でも持ち上げないなら「{NEVER}」)"));
        }
    }
    for (name, at) in kinds {
        if !listed.contains_key(&name) {
            report.add(SUPPORT_RS, at, format!("持ち上げない種類 {name} が台帳 {SSA_OPS} に無い (理由・予定の段・試験を書く)"));
        }
    }
}

/// 種類を足して台帳に書かない。
pub(crate) fn new_kind(repo: &mut Repo) {
    repo.edit(SUPPORT_RS, |text| text.replacen(&["    Tr", "ap,\n"].concat(), "    Trap,\n    /// 足した種類。\n    Extra,\n", 1));
}

/// 試験の名前を変えたのに台帳が古い名前のまま。
pub(crate) fn stale_test(repo: &mut Repo) {
    repo.edit(SSA_OPS, |text| text.replacen(&["every_unlifted_kind_ends_the_block_", "before_it"].concat(), "a_test_that_does_not_exist", 1));
}

/// 理由の欄を消す。
pub(crate) fn missing_why(repo: &mut Repo) {
    repo.edit(SSA_OPS, |text| text.lines().filter(|line| !line.starts_with(&["wh", "y = "].concat())).map(|line| format!("{line}\n")).collect());
}

/// 同じ種類を二度並べ、無い段を書く。
pub(crate) fn duplicate_row(repo: &mut Repo) {
    repo.append(SSA_OPS, "[[unlifted]]\nkind = \"Rotate\"\nops = \"x\"\nwhy = \"x\"\nlift_in = \"Z9\"\nverified = [\"x\"]\n");
}
