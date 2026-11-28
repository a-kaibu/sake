//! 検査の範囲: ワークスペースの外の unsafe と、篩型の検査を外す属性。

use std::collections::BTreeSet;

use crate::rules::{CI, CPU_MANIFEST};
use crate::{Repo, Report, arch, exceptions};

/// ワークスペースの外 (checks/) の unsafe は、docs/exceptions.toml の例外がある所だけ。
pub fn unsafe_outside(repo: &Repo, report: &mut Report) {
    let ledger = exceptions::exceptions(repo, report);
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (path, text) in repo.under("checks/", ".rs") {
        let Some(dir) = path.splitn(3, '/').take(2).reduce(|_, name| name).map(|name| format!("checks/{name}")) else { continue };
        let uses = arch::code_lines(text).any(|(_, code)| code.split(|c: char| !c.is_alphanumeric() && c != '_').any(|word| word == "unsafe"));
        if !uses {
            continue;
        }
        seen.insert(dir.clone());
        if exceptions::find(&ledger, "ARCH005-unsafe", &dir).is_none() {
            report.add(path, 1, format!("unsafe: {dir} は docs/exceptions.toml に ARCH005-unsafe の例外が無い"));
        }
    }
    for exception in ledger.iter().filter(|exception| exception.rule == "ARCH005-unsafe") {
        if exception.location.starts_with("checks/") && !seen.contains(&exception.location) {
            report.add(exceptions::EXCEPTIONS, exception.line, format!("{} はもう unsafe を使わない (例外を消す)", exception.location));
        }
    }
}

/// 篩型の検査。
pub(crate) const FLUX_SH: &str = "scripts/ci/flux.sh";
/// 検査器の効き目を確かめるために壊す所。
const ALU_RS: &str = "crates/sake-cpu/src/alu.rs";
/// その壊し方。
const FLUX_BREAK: &str = "s/^    if count == 0 {$/    if count == 32 {/";

/// 篩型の検査の範囲。
pub fn flux_scope(repo: &Repo, report: &mut Report) {
    if !repo.text(CI).contains("run: scripts/ci/flux.sh") {
        report.add(CI, 1, "CI に scripts/ci/flux.sh を走らせるジョブが無い");
    }
    if !repo.text(CPU_MANIFEST).contains("[package.metadata.flux]\nenabled = true") {
        report.add(CPU_MANIFEST, 1, "sake-cpu で Flux の検査を有効にする ([package.metadata.flux] enabled = true)");
    }
    // 検査器の効き目は、同じ意味の書き換え (`% 32` と `& 31`) ではなく、実際に桁あふれする変更
    // (shift の回数 0 の早期の return を起こらない条件にする) で確かめる。
    let flux = repo.text(FLUX_SH);
    if !flux.contains(FLUX_BREAK) || flux.contains("& 31") {
        report.add(FLUX_SH, 1, format!("検査器の効き目を、実際に桁あふれする変更 (`{FLUX_BREAK}`) で確かめていない"));
    }
    if !repo.text(ALU_RS).contains("    let count = count % 32;\n    if count == 0 {\n        return (a, Update::NONE);") {
        report.add(ALU_RS, 1, "flux.sh が壊す shift の回数 0 の扱いが無い (壊す変更を合わせる)");
    }
    let ledger = exceptions::exceptions(repo, report);
    for (path, text) in repo.under("crates/", ".rs") {
        for (line, code) in arch::code_lines(text) {
            let skips = ["flux_rs::trusted", "flux_rs::ignore", "flux::trusted", "flux::ignore"].iter().any(|attr| code.contains(attr));
            if skips && exceptions::find(&ledger, "flux-scope", path).is_none() {
                report.add(path, line, "Flux の検査を外す属性: docs/exceptions.toml に flux-scope の例外が無い");
            }
        }
    }
}

const NEXTEST: &str = ".config/nextest.toml";
const TEST_SH: &str = "scripts/ci/test.sh";
pub(crate) const TESTS_TXT: &str = "docs/tests.txt";

/// 試験の一覧 (docs/tests.txt): 空でなく、名前の順に一つずつ並び、どの試験の関数も
/// リポジトリにある (試験を消したら、走らせる前にここで見つかる)。
fn listed_tests(repo: &Repo, report: &mut Report) {
    let text = repo.text(TESTS_TXT);
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        report.add(TESTS_TXT, 1, "試験の一覧が空");
    }
    let sources: Vec<&str> = repo.under("crates/", ".rs").chain(repo.under("checks/", ".rs")).map(|(_, text)| text).collect();
    for (at, pair) in lines.windows(2).enumerate() {
        if let [before, after] = pair
            && before >= after
        {
            report.add(TESTS_TXT, at.saturating_add(2), "試験の一覧が名前の順に一つずつ並んでいない");
        }
    }
    for (at, line) in lines.iter().enumerate() {
        let Some((_, name)) = line.split_once(' ') else {
            report.add(TESTS_TXT, at.saturating_add(1), "binary と試験の名前の二つの語でない");
            continue;
        };
        let function = name.rsplit("::").next().unwrap_or(name);
        let wanted = format!("fn {function}(");
        if !sources.iter().any(|text| text.contains(&wanted)) {
            report.add(TESTS_TXT, at.saturating_add(1), format!("一覧の試験 {function} の関数が無い"));
        }
    }
}

/// 試験の時間の予算: 一つの試験の上限、全体の予算、走る試験の一覧。
pub fn test_budget(repo: &Repo, report: &mut Report) {
    let nextest = repo.text(NEXTEST);
    for profile in ["[profile.default]", "[profile.ci]"] {
        let section = nextest.split(profile).nth(1).map(|rest| rest.split("\n[").next().unwrap_or("")).unwrap_or("");
        if !section.contains("terminate-after") {
            report.add(NEXTEST, 1, format!("{profile} に一つの試験の上限 (slow-timeout の terminate-after) が無い"));
        }
    }
    let script = repo.text(TEST_SH);
    if !script.contains("cargo nextest run --workspace --locked --profile ci") {
        report.add(TEST_SH, 1, "試験は cargo nextest の ci の表で動かす");
    }
    if !script.lines().any(|line| line.strip_prefix("TOTAL_SECONDS=").is_some_and(|value| value.parse::<u32>().is_ok_and(|seconds| seconds > 0))) {
        report.add(TEST_SH, 1, "全体の時間の予算 TOTAL_SECONDS が無い");
    }
    listed_tests(repo, report);
    if !repo.text(CI).contains("run: scripts/ci/test.sh") {
        report.add(CI, 1, "CI に scripts/ci/test.sh を走らせるジョブが無い");
    }
}
