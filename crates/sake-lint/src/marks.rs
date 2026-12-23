//! 文書に書いた証拠の印 (`@test`・`@kani`) が、実在する試験と証明を指す (docs/contracts.md)。

use std::collections::BTreeSet;

use crate::scope::{TESTS_TXT, product};
use crate::{Repo, Report};

/// `@test(名前)` の名前は関数の名前、`@test(crate::binary module::name)` は試験の一覧の行。
pub(crate) fn evidence(repo: &Repo, report: &mut Report) {
    let listed: BTreeSet<&str> = repo.text(TESTS_TXT).lines().collect();
    let mut names: BTreeSet<&str> = listed.iter().filter_map(|line| line.rsplit([' ', ':']).next()).collect();
    for (_, text) in repo.under("", ".rs") {
        names.extend(text.split("fn ").skip(1).map(|rest| rest.split(['(', '<']).next().unwrap_or("")));
    }
    for (path, text) in product(repo) {
        for (line, doc) in text.lines().enumerate().map(|(at, line)| (at.saturating_add(1), line.trim_start())) {
            if !doc.starts_with("//") {
                continue;
            }
            for mark in ["@test(", "@kani("] {
                for rest in doc.split(mark).skip(1) {
                    let Some((name, _)) = rest.split_once(')') else { continue };
                    let found = if name.contains(' ') { listed.contains(name) } else { names.contains(name) };
                    if !found {
                        report.add(path, line, format!("{mark}{name}): そういう試験・証明は無い"));
                    }
                }
            }
        }
    }
}

/// 自己試験で印を足すファイル。
const ALU_RS: &str = "crates/sake-cpu/src/alu.rs";

/// 規則 evidence-marks が検出しなければならない壊し方。
pub const BREAKS: &[fn(&mut Repo)] = &[
    |repo| repo.append(ALU_RS, "/// 同じ値 @test(no_such_test_anywhere)\nfn same(a: u32) -> u32 { a }"),
    |repo| repo.append(ALU_RS, "/// 同じ値 @kani(no_such_proof_anywhere)\nfn same(a: u32) -> u32 { a }"),
    |repo| repo.append(ALU_RS, "/// 同じ値 @test(sake::gone mutex::the_default_host_matches_windows)\nfn same(a: u32) -> u32 { a }"),
];
