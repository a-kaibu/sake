//! 実ゲームの体験版で、参照実行器と翻訳した実行 (baseline と最適化) を比べる CI の手順を保つ。
//!
//! - .github/workflows/ci.yml の trials の仕事が scripts/ci/trials.sh を動かす。
//! - trials.sh は参照実行器で記録し (`--engine reference --record`)、baseline と最適化の段の両方で
//!   `replay --cross` する (どちらかを落とすと、その段の誤りが実ゲームで見えなくなる)。
//! - docs/trials.tsv に体験版が一つ以上ある。
//! - trace::cross_replay は形を `Executors::Other` で確かめてから再生する (別の実行器で、他の形は全て同じ)。
//!
//! 意味は試験 `sake::trace a_record_replays_on_the_other_executors` が確かめる。

use crate::{Repo, Report, Rule};

/// CI。
const CI: &str = ".github/workflows/ci.yml";
/// 体験版の台本。
const SCRIPT: &str = "scripts/ci/trials.sh";
/// 体験版の一覧。
const LIST: &str = "docs/trials.tsv";
/// 記録と再生。
const TRACE: &str = "crates/sake/src/trace/mod.rs";
/// CI の手順の行。
const STEP: &str = "run: scripts/ci/trials.sh";
/// 比べる段。
const ENGINES: &str = "for engine in baseline optimizing; do";
/// 参照実行器で記録する選択肢。
const RECORD: &str = "--engine reference --codepage \"$codepage\" --steps \"$steps\" --virtual-clock --no-guest --record \"$record\"";
/// 別の実行器での再生。
const CROSS: &str = "--engine \"$engine\" --no-guest --cross";
/// cross_replay の形の確かめ。
const SHAPE: &str = "shape(trace, executor, program, options, Executors::Other)?;";

/// 体験版で実行器どうしを比べる手順が揃っている。
pub fn trials_cross(repo: &Repo, report: &mut Report) {
    if !repo.text(CI).contains(STEP) {
        report.add(CI, 1, "CI が scripts/ci/trials.sh (体験版で実行器どうしを比べる) を動かしていない");
    }
    let script = repo.text(SCRIPT);
    for (needle, why) in [(ENGINES, "baseline と最適化の段の両方を比べていない"), (RECORD, "参照実行器で記録していない"), (CROSS, "replay --cross で別の実行器として再生していない")] {
        if !script.contains(needle) {
            report.add(SCRIPT, 1, why);
        }
    }
    if !repo.text(LIST).lines().any(|line| !line.starts_with('#') && !line.trim().is_empty()) {
        report.add(LIST, 1, "比べる体験版が無い");
    }
    let cross = repo.text(TRACE).split("pub fn cross_replay<").nth(1).and_then(|rest| rest.split("\n}\n").next()).unwrap_or("");
    if !cross.contains(SHAPE) {
        report.add(TRACE, 1, "cross_replay が形を Executors::Other で確かめていない");
    }
}

/// 自己試験: 最適化の段だけを比べる。
pub(crate) fn one_engine(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replacen(ENGINES, "for engine in optimizing; do", 1));
}

/// 自己試験: CI から外す。
pub(crate) fn not_run(repo: &mut Repo) {
    repo.edit(CI, |text| text.replacen(STEP, "run: true", 1));
}

/// 自己試験: 体験版を全て外す。
pub(crate) fn empty_list(repo: &mut Repo) {
    repo.edit(LIST, |text| text.lines().filter(|line| line.starts_with('#')).flat_map(|line| [line, "
"]).collect());
}

/// 自己試験: 形を確かめずに再生する。
pub(crate) fn unchecked(repo: &mut Repo) {
    repo.edit(TRACE, |text| text.replacen(SHAPE, "", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "trials-cross",
    kind: crate::Kind::Structure,
    about: "CI は docs/trials.tsv の体験版を参照実行器で記録し、baseline と最適化の段で replay --cross して結果が同じことを確かめる (cross_replay は実行器の他の形を全て比べる)",
    check: trials_cross,
    breaks: &[one_engine, not_run, empty_list, unchecked],
};
