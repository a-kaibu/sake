//! 入れ子の Cargo.lock (checks/*・fuzz) は、持っているワークスペースの crate の依存をワークスペースの
//! Cargo.lock と同じだけ持つ。
//!
//! ワークスペースに crate を足して依存を張り替えると、ワークスペースの Cargo.lock だけが新しくなり、
//! 別の lock を持つ検査 (x86-oracle は `--locked` で作る) が CI で初めて落ちる (sake-guestmem を足した
//! PR #54)。ここは入れ子の lock の中のワークスペースの crate (source の無い package) ごとに、architecture.toml
//! の依存のうちワークスペースの crate が、入れ子の lock にも package としてあるかを確かめる。

use std::collections::BTreeSet;

use crate::{Repo, Report, Rule};

/// 別の lock を持つ所。
const NESTED: [&str; 5] = ["checks/arm64-oracle/Cargo.lock", "checks/x86-oracle/Cargo.lock", "checks/testfloat/Cargo.lock", "checks/sst/Cargo.lock", "fuzz/Cargo.lock"];

/// lock の中の、source の無い (パスで引いた) package の名前。
fn path_packages(text: &str) -> BTreeSet<String> {
    let mut packages = BTreeSet::new();
    for block in text.replace("\r\n", "\n").split("[[package]]\n").skip(1) {
        let name = block.lines().find_map(|line| line.strip_prefix("name = \"")).and_then(|rest| rest.strip_suffix('"'));
        if let Some(name) = name.filter(|_| !block.lines().any(|line| line.starts_with("source = "))) {
            packages.insert(name.to_owned());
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
        let held = path_packages(repo.text(lock));
        for component in components.iter().filter(|component| held.contains(&component.name)) {
            let local = component.dependencies.iter().filter(|dep| components.iter().any(|other| &other.name == *dep));
            for dep in local.filter(|dep| !held.contains(*dep)) {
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
    breaks: &[|repo| repo.edit("checks/x86-oracle/Cargo.lock", |text| text.replacen("[[package]]\nname = \"sake-guestmem\"\nversion = \"0.1.0\"\ndependencies = [\n \"flux-rs\",\n \"sake-cpu\",\n]\n\n", "", 1))],
};
