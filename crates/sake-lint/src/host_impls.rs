//! 実行時 (crates/sake/src) はホストの境界 (Namespace・Transfers・Clock・Console・Control・Speaker・Screen・Input) を
//! 定めるだけで、OS のホストも偽のホストも持たない (構造レビュー 86fb192 の段階 3-3)。
//!
//! OS のホストは sake-host-native、試験の偽のホストは sake-host-fake にある。実行時の中でホストを実装して
//! よいのは、借りたホストを渡す包み (host/borrow.rs)、組み合わせの総称 (host/mod.rs)、記録・再生・台本の
//! ホスト (trace/) だけ。他の所に実装を書くと、製品のライブラリに試験の道具や OS の機能が戻ってくる。

use crate::{Repo, Report, Rule};

/// ホストの境界の trait。
const TRAITS: [&str; 12] = ["Storage", "Namespace", "Transfers", "Clock", "Console", "Control", "Speaker", "Screen", "Input", "Host", "Services", "Immediate"];
/// 実行時の中でホストを実装してよいファイル。
const ALLOWED: [&str; 5] = [
    "crates/sake/src/host/borrow.rs",
    "crates/sake/src/host/mod.rs",
    "crates/sake/src/trace/recorder.rs",
    "crates/sake/src/trace/replayer.rs",
    "crates/sake/src/trace/scripted.rs",
];

/// 行が `impl … <ホストの trait> for …` か。
fn implements_host(line: &str) -> Option<&'static str> {
    let rest = line.trim_start().strip_prefix("impl")?;
    let rest = rest.split_once(" for ")?.0;
    let name = rest.rsplit([' ', '>', ':']).next().unwrap_or_default();
    let name = name.rsplit("::").next().unwrap_or_default();
    TRAITS.iter().copied().find(|known| *known == name)
}

/// 実行時の中のホストの実装は、許した所だけ。
fn host_impls(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        if ALLOWED.contains(&path) {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            if let Some(name) = implements_host(line) {
                report.add(path, at.saturating_add(1), format!("実行時の中で {name} を実装している: OS のホストは sake-host-native、試験の偽のホストは sake-host-fake に置く"));
            }
        }
    }
}

/// 規則 host-impls と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "host-impls",
    kind: crate::Kind::Structure,
    about: "実行時 (sake) はホストの境界を定めるだけで、OS のホスト (sake-host-native) と偽のホスト (sake-host-fake) を持たない。実装してよいのは借りの包み・総称・記録と再生のホストだけ",
    check: host_impls,
    breaks: &[
        |repo| repo.edit("crates/sake/src/host/fake.rs", |_| "pub struct FakeHost;\nimpl Clock for FakeHost {\n}\n".to_owned()),
        |repo| repo.append("crates/sake/src/run.rs", "impl<'a> crate::host::Storage for Disk<'a> {\n}"),
        |repo| repo.append("crates/sake/src/run/io.rs", "impl crate::host::Transfers for Disk {\n}"),
        |repo| repo.append("crates/sake/src/session.rs", "    impl super::host::Input for Keys {}"),
    ],
};
