//! 規則 `test-build-once`: 試験のビルドは、同じ仕事を試験の実行ファイルやゲストの数だけ繰り返さない。
//!
//! - sake の実行統括と互換層は、ホストと実行器の型ごとに作られる。crates/sake/tests の一つ一つが `sake::run::run_program` を
//!   直に呼ぶと、約 60 本の実行ファイルの全てが sake の全体を最適化つきで作り直す。偽のホストで動かす試験は
//!   `FakeHost::run` か `sake_runner::Runner` を使う (どちらも型の引数を持たず、一度だけ作られる)。
//! - crates/sake/tests/guests.rs の性質試験の仕掛け (proptest) は、ゲストごとの試験を作るマクロの外に一つだけ置く。
//! - ゲストは並べてビルドする (`sake_guestbuild::each`)。

use crate::{Repo, Report, Rule};

/// 実行統括を型の引数つきで呼ぶ関数。
const RUNNERS: [&str; 3] = ["run", "run_program", "run_with"];

/// 自分の実行器で動かすので、直に呼ぶ試験と、その実行器。
const OWN_EXECUTORS: [(&str, &str); 2] = [
    ("crates/sake/tests/profile.rs", "Metered"),
    ("crates/sake/tests/vmfail.rs", "impl Executor for CappedReference"),
];

/// 縦断シナリオの試験。
const GUESTS: &str = "crates/sake/tests/guests.rs";
/// ゲストごとの試験を作るマクロの始まり。
const SCENARIOS: &str = "macro_rules! scenarios {";
/// ゲストのビルド。
const BUILD: &str = "crates/sake-testkit/build.rs";

/// `line` が `sake::run` から名前で取り込むか、道筋で呼ぶ実行の関数。
fn direct(line: &str) -> Option<&'static str> {
    let (_, rest) = line.split_once("sake::run::")?;
    let names = rest.strip_prefix('{').map_or(rest, |list| list.split('}').next().unwrap_or(list));
    let mut words = names.split(',').map(|name| name.trim().split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or(""));
    RUNNERS.into_iter().find(|runner| words.any(|word| word == *runner) || rest.contains(&format!("::{runner}(")))
}

/// 規則 `test-build-once` の検査。
pub fn build_once(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/tests/", ".rs") {
        if OWN_EXECUTORS.iter().any(|(own, executor)| *own == path && text.contains(executor)) {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            if let Some(runner) = direct(line).filter(|_| !line.trim_start().starts_with("//")) {
                report.add(path, at.saturating_add(1), format!("sake::run::{runner} を直に呼ぶと、この試験が sake の全体を作り直す (FakeHost::run か sake_runner::Runner を使う)"));
            }
        }
    }
    match repo.text(GUESTS).split_once(SCENARIOS) {
        Some((_, scenarios)) if !scenarios.contains("proptest!") => {}
        Some(_) => report.add(GUESTS, 1, "ゲストごとの試験を作るマクロが proptest! を持つ (仕掛けをゲストの数だけ作る。any_working_host_matches_windows を呼ぶ)"),
        None => report.add(GUESTS, 1, format!("ゲストごとの試験を作るマクロ ({SCENARIOS}) が無い")),
    }
    if !repo.text(BUILD).contains("sake_guestbuild::each(&list, ") {
        report.add(BUILD, 1, "ゲストを一つずつビルドしている (sake_guestbuild::each で並べる)");
    }
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "test-build-once",
    kind: crate::Kind::Structure,
    about: "偽のホストの試験は一度だけ作られる入口 (FakeHost::run・sake_runner) で動かし、性質試験の仕掛けをゲストごとに作らず、ゲストを並べてビルドする",
    check: build_once,
    breaks: &[
        |repo| repo.append("crates/sake/tests/window.rs", "use sake::run::{Program, Reference, run_program};"),
        |repo| repo.append("crates/sake/tests/abort.rs", "use sake::run::run;"),
        |repo| repo.append("crates/sake/tests/common/scenario.rs", "fn again(host: &mut FakeHost) { sake::run::run_with(host, &mut Reference, &[], Options::default()); }"),
        |repo| repo.edit("crates/sake/tests/vmfail.rs", |text| text.replace("impl Executor for CappedReference", "impl Other for CappedReference")),
        |repo| repo.edit(GUESTS, |text| text.replacen("super::any_working_host_matches_windows($index);", "proptest!(|(behavior in super::behaviors::behaviors())| {});", 1)),
        |repo| repo.edit(BUILD, |text| text.replace("sake_guestbuild::each(&list, |entry| {", "list.iter().try_for_each(|entry| {")),
    ],
};
