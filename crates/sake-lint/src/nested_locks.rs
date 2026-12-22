//! 入れ子の Cargo.lock (checks/*・fuzz) は、持っているワークスペースの crate の依存をワークスペースの
//! Cargo.lock と同じだけ持つ。
//!
//! ワークスペースに crate を足して依存を張り替えると、ワークスペースの Cargo.lock だけが新しくなり、
//! 別の lock を持つ検査 (x86-oracle は `--locked` で作る) が CI で初めて落ちる (sake-guestmem を足した
//! PR #54、外の crate の md-5 を足した PR #179)。ここは入れ子の lock の中のワークスペースの crate (source の無い
//! package) ごとに、architecture.toml の依存が、ワークスペースの crate も外の crate も、入れ子の lock に package としてあるかを確かめる。

use std::collections::BTreeSet;

use crate::{Repo, Report, Rule};

/// 別の lock を持つ所。
const NESTED: [&str; 5] = ["checks/arm64-oracle/Cargo.lock", "checks/x86-oracle/Cargo.lock", "checks/testfloat/Cargo.lock", "checks/sst/Cargo.lock", "fuzz/Cargo.lock"];

/// lock の中の package の名前。
struct Packages {
    /// source の無い (パスで引いた) もの。
    local: BTreeSet<String>,
    /// 全て。
    all: BTreeSet<String>,
}

/// lock の中の package の名前を集める。
fn packages(text: &str) -> Packages {
    let mut packages = Packages { local: BTreeSet::new(), all: BTreeSet::new() };
    for block in text.replace("\r\n", "\n").split("[[package]]\n").skip(1) {
        let name = block.lines().find_map(|line| line.strip_prefix("name = \"")).and_then(|rest| rest.strip_suffix('"'));
        let Some(name) = name else { continue };
        packages.all.insert(name.to_owned());
        if !block.lines().any(|line| line.starts_with("source = ")) {
            packages.local.insert(name.to_owned());
        }
    }
    packages
}

/// 入れ子の lock は、持っているワークスペースの crate の依存 (architecture.toml の表。dev-dependencies は
/// 入れ子の lock に入らないので表に無い) を全て持つ。
fn nested_locks(repo: &Repo, report: &mut Report) {
    let components = crate::arch::components(repo, report);
    for lock in NESTED {
        if !repo.has(lock) {
            report.add(lock, 1, "入れ子の Cargo.lock が無い (nested_locks.rs の一覧を直す)");
            continue;
        }
        let held = packages(repo.text(lock));
        for component in components.iter().filter(|component| held.local.contains(&component.name)) {
            for dep in component.dependencies.iter().filter(|dep| !held.all.contains(*dep)) {
                report.add(lock, 1, format!("{} の依存 {dep} が無い (ディレクトリで cargo update -w を走らせる)", component.name));
            }
        }
    }
}

/// 規則 nested-locks と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "nested-locks",
    kind: crate::Kind::Structure,
    about: "入れ子の Cargo.lock (checks/*・fuzz) はワークスペースの crate の依存をワークスペースの Cargo.lock と同じだけ持つ (--locked の検査が CI で初めて落ちない)",
    check: nested_locks,
    breaks: &[
        |repo| repo.edit("checks/x86-oracle/Cargo.lock", |text| text.replacen("[[package]]\nname = \"sake-guestmem\"\nversion = \"0.1.0\"\ndependencies = [\n \"flux-rs\",\n \"sake-isa\",\n]\n\n", "", 1)),
        |repo| repo.edit("fuzz/Cargo.lock", |text| text.replacen("[[package]]\nname = \"md-5\"\n", "[[package]]\nname = \"md-4\"\n", 1)),
    ],
};
