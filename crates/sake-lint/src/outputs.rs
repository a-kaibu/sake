//! 記録と再生 (`trace/`) は実行器を決め打ちしない (レビュー ada52fb7 §4)。
//!
//! 記録と再生は `Reference` を名指しせず、呼び出し側が渡した実行器で実行し、その識別を見出しに持つ。
//! 記録が画面と音を記録し、再生がそれを比べることは、試験 `sake::trace` (docs/guards.toml の
//! trace-outputs) が確かめる。

use crate::{Repo, Report, Rule};

/// 記録と再生は実行器を決め打ちしない。
pub fn trace_executor(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/trace/", ".rs") {
        for (at, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("Reference") {
                report.add(path, at.saturating_add(1), "記録と再生が実行器を決め打ちしている (呼び出し側の実行器で実行し、その識別を見出しに持つ)");
            }
        }
    }
}

/// 自己試験: 記録が参照実行器で実行する。
pub(crate) fn fixed_executor(repo: &mut Repo) {
    repo.edit("crates/sake/src/trace/mod.rs", |text| text.replacen("let outcome = run_program(&mut recorder, &mut *executor, program, options);", "let outcome = run_program(&mut recorder, &mut crate::run::Reference, program, options);", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "trace-executor",
    kind: crate::Kind::Structure,
    about: "記録と再生は実行器を決め打ちせず、呼び出し側が渡した実行器で実行する",
    check: trace_executor,
    breaks: &[fixed_executor],
};
