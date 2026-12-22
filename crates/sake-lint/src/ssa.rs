//! Guest SSA の変換の約束 (docs/plan.md の E1): ブロックを変換する関数 (`&Block` を受け取って
//! `Block` を返す公開の関数) は、どれも翻訳の検証の試験が z3 で前後の同値を確かめる。
//!
//! - 変換 `NAME` ごとに、試験 (tests/ssa/smt.rs) に `fn NAME_is_equivalent_...` がある。
//! - その試験の答えの照合は `unsat` (同値) を求める。
//! - CI のジョブ test は試験の前に、週次の変異試験も、固定した版の z3 を入れる (scripts/ci/z3.sh)。

use crate::{Kind, Repo, Report, Rule};

/// 規則 ssa-validated。
pub(crate) const RULE: Rule = Rule {
    id: "ssa-validated", kind: Kind::Ledger,
    about: "Guest SSA のブロックを変換する関数は、どれも翻訳の検証の試験 (tests/ssa/smt.rs) が z3 で前後の同値 (unsat) を確かめ、全ての試験を走らせる CI のジョブは z3 を入れる",
    check: ssa_validated,
    breaks: &[
        |repo| repo.append("crates/sake-ssa/src/simplify.rs", "/// 二度の簡約。\npub fn twice(block: &Block) -> Block { simplify(&simplify(block)) }"),
        |repo| repo.edit(SMT_TESTS, |text| text.replace("fn simplify_is_equivalent_", "fn simplify_runs_")),
        |repo| repo.edit(SMT_TESTS, |text| text.replace("assert_eq!(answer, \"unsat\"", "assert_ne!(answer, \"unknown\"")),
        |repo| repo.edit(crate::rules::CI, |text| text.replace("scripts/ci/nextest.sh && scripts/ci/z3.sh", "scripts/ci/nextest.sh")),
        |repo| repo.edit(crate::weekly::WEEKLY, |text| text.replace("          scripts/ci/z3.sh\n", "")),
    ],
};

/// Guest SSA の crate のコード。
pub(crate) const SSA_SRC: &str = "crates/sake-ssa/src/";
/// 翻訳の検証の試験。
pub(crate) const SMT_TESTS: &str = "crates/sake-ssa/tests/ssa/smt.rs";
/// 同値を求める照合。
const UNSAT: &str = "assert_eq!(answer, \"unsat\"";
/// z3 を入れる段。
const Z3: &str = "scripts/ci/z3.sh";

/// 製品の試験を動かす段。
const PRODUCT_TESTS: &str = "\n        run: scripts/ci/test.sh product";

/// CI の試験のジョブが、試験の前に z3 を入れるか。
fn test_installs_z3(repo: &Repo) -> bool {
    job_body(repo.text(crate::rules::CI), "  test:").split_once(PRODUCT_TESTS).is_some_and(|(before, _)| before.contains(Z3))
}

/// 公開の関数の行なら、その名前。
fn public_fn(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix("pub fn ")?;
    rest.split(['(', '<']).next()
}

/// ブロックを変換する関数は、どれも z3 で前後の同値を確かめる試験を持つ。
pub(crate) fn ssa_validated(repo: &Repo, report: &mut Report) {
    let tests = repo.text(SMT_TESTS);
    if !tests.contains(UNSAT) {
        report.add(SMT_TESTS, 1, format!("z3 の答えが同値 (unsat) であることを確かめていない (`{UNSAT}` が無い)"));
    }
    if !test_installs_z3(repo) {
        report.add(crate::rules::CI, 1, format!("ジョブ test が試験の前に z3 を入れていない (`{Z3}`)"));
    }
    if !job_body(repo.text(crate::weekly::WEEKLY), "  mutants:").contains(Z3) {
        report.add(crate::weekly::WEEKLY, 1, format!("ジョブ mutants が z3 を入れていない (`{Z3}`)"));
    }
    for (path, text) in repo.under(SSA_SRC, ".rs") {
        for (at, line) in text.lines().enumerate() {
            let Some(name) = public_fn(line) else { continue };
            if !(line.contains("&Block") && line.contains("-> Block")) {
                continue;
            }
            if !tests.contains(&format!("fn {name}_is_equivalent_")) {
                report.add(path, at.saturating_add(1), format!("ブロックを変換する {name} の前後の同値を、{SMT_TESTS} の fn {name}_is_equivalent_... が z3 で確かめていない"));
            }
        }
    }
}

/// ワークフローの `job` (`  名前:` の行) の本体: 次の同じ深さの行の手前まで。
fn job_body(workflow: &str, job: &str) -> String {
    workflow
        .lines()
        .skip_while(|line| *line != job)
        .skip(1)
        .take_while(|line| !line.starts_with("  ") || line.starts_with("   "))
        .collect::<Vec<_>>()
        .join("\n")
}

/// z3 への問い。
pub(crate) const SMT_RS: &str = "crates/sake-ssa/src/smt.rs";

/// 自己試験: 検証の無い変換を足す・検証の名前や答えの照合を変える・z3 を入れない。
pub(crate) const VALIDATED_BREAKS: [fn(&mut Repo); 6] = [
    |repo| repo.append("crates/sake-ssa/src/simplify.rs", "/// 二度の簡約。\npub fn twice(block: &Block) -> Block { simplify(&simplify(block)) }"),
    |repo| repo.append("crates/sake-ssa/src/dedupe.rs", "/// 二度の削減。\npub fn twice<M: Isa>(block: &Block<M>) -> Block<M> { dedupe_loads(&dedupe_loads(block)) }"),
    |repo| repo.edit(SMT_TESTS, |text| text.replace("fn simplify_is_equivalent_", "fn simplify_runs_")),
    |repo| repo.edit(SMT_TESTS, |text| text.replace("assert_eq!(answer, \"unsat\"", "assert_ne!(answer, \"unknown\"")),
    |repo| repo.edit(crate::rules::CI, |text| text.replace("scripts/ci/nextest.sh && scripts/ci/z3.sh", "scripts/ci/nextest.sh")),
    |repo| repo.edit(crate::weekly::WEEKLY, |text| text.replace("          scripts/ci/z3.sh\n", "")),
];
