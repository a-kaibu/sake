//! Guest SSA の変換の約束 (docs/plan.md の E1): ブロックを変換する関数 (`&Block` を受け取って
//! `Block` を返す公開の関数) は、どれも翻訳の検証の試験が z3 で前後の同値を確かめる。
//!
//! - 変換 `NAME` ごとに、試験 (tests/ssa/smt.rs) に `fn NAME_is_equivalent...` がある。
//! - その試験の答えの照合は `unsat` (同値) を求める。
//! - CI の Linux 試験では、SSA を担当する分割が試験の前に z3 を入れる。
//!   分割しない test と週次の変異試験でも z3 を入れる。

use crate::{Repo, Report};

/// Guest SSA の crate のコード。
pub(crate) const SSA_SRC: &str = "crates/sake-ssa/src/";
/// 翻訳の検証の試験。
pub(crate) const SMT_TESTS: &str = "crates/sake-ssa/tests/ssa/smt.rs";
/// 同値を求める照合。
const UNSAT: &str = "assert_eq!(answer, \"unsat\"";
/// z3 を入れる段。
const Z3: &str = "apt-get install -y --no-install-recommends z3";

/// Linux 試験をどの分割でビルドするか。
pub(crate) const TEST_SHARD_PLAN: &str = "scripts/ci/test_shards.toml";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TestShardPlan {
    targets: [Vec<String>; 4],
}

fn test_installs_z3(repo: &Repo, report: &mut Report) -> bool {
    let ci = repo.text(crate::rules::CI);
    let test = job_body(ci, "  test:");
    if !test.lines().any(|line| line == "    needs: test_shards") {
        return test.split_once("\n        run: scripts/ci/test.sh").is_some_and(|(before, tail)| {
            before.contains(Z3) && (tail.is_empty() || tail.starts_with('\n'))
        });
    }

    let Some(plan) = crate::doc::load::<TestShardPlan>(repo, TEST_SHARD_PLAN, report) else { return false };
    let solver = plan.value.targets.iter().enumerate().flat_map(|(shard, targets)| {
        targets.iter().filter(|target| target.as_str() == "ssa").map(move |_| shard)
    });
    let worker = job_body(ci, "  test_shards:");
    solver.eq([1]) && worker.split_once("\n        run: scripts/ci/test.sh --shard ").is_some_and(|(before, _)| {
        before.contains("\n        shard: [0, 1, 2, 3]\n")
            && before.contains(&format!("\n        if: matrix.shard == 1\n        run: command -v z3 || sudo {Z3}\n"))
    })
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
    if !test_installs_z3(repo, report) {
        report.add(crate::rules::CI, 1, format!("SSA の分割またはジョブ test が試験の前に z3 を入れていない (`{Z3}`)"));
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
            if !tests.contains(&format!("fn {name}_is_equivalent")) {
                report.add(path, at.saturating_add(1), format!("ブロックを変換する {name} の前後の同値を、{SMT_TESTS} の fn {name}_is_equivalent... が z3 で確かめていない"));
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
        .take_while(|line| !(line.starts_with("  ") && !line.starts_with("   ")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Guest SSA のブロックの実行。
pub(crate) const EVAL_RS: &str = "crates/sake-ssa/src/eval.rs";

/// ブロックの実行は、書き込みのたびにブロックの命令の範囲との重なりと、呼び出し側の書き換えの
/// 問い (別名) を確かめ、書き換えたらその命令の後で止まる。`eval` は `eval_watched` を通る。
pub fn ssa_rewrite(repo: &Repo, report: &mut Report) {
    let text = repo.text(EVAL_RS).replace("\r\n", "\n");
    for (needle, why) in [
        ("    eval_watched(block, cpu, bus, |_| false)", "eval が eval_watched を通らない"),
        ("changed = changed || overlaps(block, machine.value(addr)?, len) || rewritten(bus);", "書き込みのたびにブロックの命令の書き換えを確かめていない"),
        ("        if changed {\n            return Ok(Ran { steps: done.saturating_add(1), cpu: now, fault: None, rewritten: true });", "書き換えた命令の後で止まっていない"),
    ] {
        if !text.contains(needle) {
            report.add(EVAL_RS, 1, format!("{why} (自分を書き換えたブロックが古い命令を走らせる)"));
        }
    }
    let performs = text.matches("perform(&machine, bus, &mut sse, &mut wide, effect)").count();
    if performs != 1 {
        report.add(EVAL_RS, 1, format!("作用を行う所が {performs} か所ある (eval_watched の一か所だけにする)"));
    }
}

/// 命令の読み取り。
pub(crate) const DECODE_RS: &str = "crates/sake-cpu/src/decode.rs";
/// Guest SSA への持ち上げ。
pub(crate) const LIFT_RS: &str = "crates/sake-ssa/src/lift.rs";
/// 読み出しの重複の除去。
pub(crate) const DEDUPE_RS: &str = "crates/sake-ssa/src/dedupe.rs";
/// z3 への問い。
pub(crate) const SMT_RS: &str = "crates/sake-ssa/src/smt.rs";

/// LOCK (と暗黙に不可分なメモリとの XCHG) は命令の不可分さとして IR に残り、重複の除去は
/// それを越えて読み出しを使い回さず、翻訳の検証は不可分さの違いを同値と見なさない。
pub fn ssa_atomic(repo: &Repo, report: &mut Report) {
    for (path, needle, why) in [
        (DECODE_RS, "if prefixes.lock || implicit { Atomicity::Locked }", "LOCK の接頭辞かメモリとの XCHG を不可分としていない"),
        (DECODE_RS, "matches!(op, Op::Xchg { a: Place::Mem(_), .. })", "メモリとの XCHG を暗黙に不可分としていない"),
        (LIFT_RS, "lifter.instruction(inst.op, inst.atomicity, next)", "持ち上げが命令の不可分さを Step に渡していない"),
        (DEDUPE_RS, "        if locked(k) {\n            // バリア: 前の読み出しを忘れ、この命令の読み出しも覚えない。\n            known.clear();\n            continue;", "重複の除去が不可分な命令をバリアにしていない"),
        (SMT_RS, "(x.first, x.end, x.atomicity) != (y.first, y.end, y.atomicity)", "翻訳の検証が命令の不可分さを比べていない"),
    ] {
        if !repo.text(path).replace("\r\n", "\n").contains(needle) {
            report.add(path, 1, format!("{why} (並列にしたときに不可分な読み書きが崩れる)"));
        }
    }
}

/// 書き込みのたびの呼び出し側の書き換えの問いを外す。
pub(crate) fn unwatched_write(repo: &mut Repo) {
    repo.edit(EVAL_RS, |text| text.replace(&[" || rewr", "itten(bus)"].concat(), ""));
}

/// 書き換えた命令の後で止まらない。
pub(crate) fn no_stop_after_rewrite(repo: &mut Repo) {
    repo.edit(EVAL_RS, |text| text.replace(&["        if chan", "ged {"].concat(), "        if false {"));
}
