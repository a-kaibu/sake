//! 実行統括 (crates/sake/src/run.rs と run/) は、区切って進める前段 (session) を知らない (構造レビュー
//! 86fb192 の段階 3: run と session の循環を解く)。
//!
//! 区切りの長さと待ち方・返った理由 (Slice・Wait・Pause・Requests) は実行統括の型 (run/slice.rs) で、
//! session はそれを受け取るだけ。実行統括のコードが session の道筋を書くと、二つが互いを使う循環に戻る
//! (文書のリンクは構わない)。

use crate::{Repo, Report, Rule};

/// 実行統括のファイルか。
fn in_run(path: &str) -> bool {
    path == "crates/sake/src/run.rs" || path.starts_with("crates/sake/src/run/")
}

/// 実行統括のコード (コメントを除く) は session の道筋を書かない。
fn run_layers(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/", ".rs").filter(|(path, _)| in_run(path)) {
        for (at, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            if code.contains("session::") {
                report.add(path, at.saturating_add(1), "実行統括が session を使っている: 区切りの型は run の側 (run/slice.rs) に置き、session が run を使う一方向にする");
            }
        }
    }
}

/// 規則 run-layers と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "run-layers",
    kind: crate::Kind::Structure,
    about: "実行統括 (run) は区切って進める前段 (session) を使わない。区切りの型は run が持ち、session が run を使う一方向",
    check: run_layers,
    breaks: &[
        |repo| repo.append("crates/sake/src/run/io.rs", "use crate::session::Flow;"),
        |repo| repo.append("crates/sake/src/run.rs", "fn flow() -> super::session::Flow { super::session::Flow::default() }"),
    ],
};
