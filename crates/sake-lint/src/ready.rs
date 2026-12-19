//! 要求の終端の時刻の分からない状態を、要求が無いこととも今終端することとも混ぜない (レビュー ada52fb7 §5b)。
//!
//! `Transfers::next_ready` は 3 状態 (`Ready::Idle` / `Ready::Pending` / `Ready::At`) を返す。`Pending` を `Idle` と
//! 同じに扱うと、実行は待つ出来事が無いとして止まり (Hung)、答えを捨てるか時刻 0 に読み替えると、時計を進めずに
//! 回り続ける。ここでは:
//! - `Ready` に `#[must_use]` が付いている (答えを捨てる文はコンパイラが警告する)。
//! - `let _ = ….next_ready()` で答えを捨てない。
//! - `next_ready` を呼ぶ実行統括 (crates/sake/src/run.rs) は `Ready::Pending` を一つだけの腕で扱い、他の状態と
//!   `|` で混ぜない。
//!
//! 3 状態がどの区切りでも同じ実行になり空回りしないことは、試験
//! `unannounced_completions_give_the_same_run_without_idle_waits` が確かめる。

use crate::{Repo, Report, Rule};

/// `Ready` の宣言。
const HOST: &str = "crates/sake/src/host/mod.rs";
/// 実行統括。
const RUN: &str = "crates/sake/src/run.rs";

/// 3 状態を混ぜない。
pub fn ready_kept(repo: &Repo, report: &mut Report) {
    let host = repo.text(HOST);
    let declared = host.lines().collect::<Vec<_>>();
    let at = declared.iter().position(|line| line.trim() == "pub enum Ready {");
    match at {
        None => report.add(HOST, 1, "pub enum Ready が無い (要求の終端の 3 状態)"),
        Some(at) => {
            let attrs = declared.get(at.saturating_sub(4)..at).unwrap_or(&[]);
            if !attrs.iter().any(|line| line.trim() == "#[must_use]") {
                report.add(HOST, at.saturating_add(1), "Ready に #[must_use] が無い (next_ready の答えを捨てられる)");
            }
        }
    }
    for root in ["crates/sake/src/", "crates/sake-node/src/", "crates/sake-bench/src/"] {
        for (path, text) in repo.under(root, ".rs") {
            for (at, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if code.contains("let _") && code.contains(".next_ready()") {
                    report.add(path, at.saturating_add(1), "next_ready の答えを捨てている (Pending を見落とす)");
                }
            }
        }
    }
    let run = repo.text(RUN);
    if run.contains(".next_ready()") {
        let mut alone = 0usize;
        for (at, line) in run.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("").trim();
            if code.contains("Ready::Pending") && code.contains('|') && code.contains("=>") && code.split("=>").next().unwrap_or("").contains('|') {
                report.add(RUN, at.saturating_add(1), "Ready::Pending を他の状態と同じ腕で扱っている (要求の無いことや今の終端と混ぜない)");
            }
            if code.starts_with("Ready::Pending =>") {
                alone = alone.saturating_add(1);
            }
        }
        if alone == 0 {
            report.add(RUN, 1, "next_ready を呼ぶのに Ready::Pending だけの腕が無い (時刻の分からない要求を扱う)");
        }
    }
}

/// 自己試験: 時刻の分からない要求を、要求の無いことと同じに扱う。
pub(crate) fn pending_as_idle(repo: &mut Repo) {
    repo.edit(RUN, |text| text.replacen("            Ready::Idle => (None, false),\n            Ready::Pending => (None, true),", "            Ready::Idle | Ready::Pending => (None, false),", 1));
}

/// 自己試験: 答えを捨てる。
pub(crate) fn dropped_answer(repo: &mut Repo) {
    repo.edit("crates/sake/src/trace/recorder.rs", |text| text.replacen("        let ready = self.host.next_ready();", "        let _ = self.host.next_ready();\n        let ready = self.host.next_ready();", 1));
}

/// 自己試験: `#[must_use]` を外す。
pub(crate) fn unmarked(repo: &mut Repo) {
    repo.edit(HOST, |text| text.replacen("#[must_use]\n#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum Ready {", "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum Ready {", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "ready-kept",
    kind: crate::Kind::Pin,
    about: "要求の終端の 3 状態 (Ready) は #[must_use] で、next_ready の答えを捨てず、実行統括は Ready::Pending を他の状態と混ぜずに扱う",
    check: ready_kept,
    breaks: &[pending_as_idle, dropped_answer, unmarked],
};
