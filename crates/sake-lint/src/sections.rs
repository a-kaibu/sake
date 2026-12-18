//! クリティカルセクションの待ちの約束。
//!
//! 他のスレッドが持つセクションへ入ろうとしたスレッドは、セクションの合図を待ち、起こされたら
//! 入り直す。抜けたスレッドが待つスレッドを起こさないか、起きたスレッドが入り直さずに戻るか、
//! 待ったまま終わったスレッドを数え続けると、排他が破れるか、どのスレッドも入れなくなる。

use crate::{Repo, Report, Rule};

const SYNC: &str = "crates/sake/src/win/kernel32/sync.rs";
const CALLS: &str = "crates/sake/src/win/calls.rs";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 5] = [
    (SYNC, "ctx.env().kernel.signal(process, wake, SignalOp::Set(1))?;", "抜けたスレッドが、待つスレッドを起こさない"),
    (SYNC, "WaitOutcome::Signaled { .. } => enter(ctx, cs, true),", "起こされたスレッドが入り直さない"),
    (CALLS, "let reply = super::kernel32::sync::woken(&mut ctx::Ctx::new(self, env, at), cs, outcome)?;", "セクションの待ちが解けても、入り直しを経ずに戻る"),
    (CALLS, "super::kernel32::sync::abandon(&mut self.kernel32, cs)?;", "待ったまま終わったスレッドを、待つスレッドに数え続ける"),
    (CALLS, "self.kernel32.sections.clear();", "終わったプロセスのセクションの状態が残る"),
];

/// セクションの待ちは、起こされて入り直すことで解ける。
pub fn sections_rewait(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
    // 起こされたスレッドが所有を受け取る形 (Windows と違い、割り込んだスレッドとの順が変わる) にしない。
    if repo.text(SYNC).contains("section.owner = Some(waiter)") {
        report.add(SYNC, 1, "抜けるときに待つスレッドへ所有を渡している (Windows は起こすだけ)");
    }
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 3] = [no_signal, no_retry, no_abandon];

/// 自己試験: 抜けても起こさない。
fn no_signal(repo: &mut Repo) {
    repo.edit(SYNC, |text| text.replace(&["ctx.env().kernel.signal(process, wake, SignalOp::", "Set(1))?;"].concat(), "let _ = wake;"));
}

/// 自己試験: 起こされたら入り直さずに戻る。
fn no_retry(repo: &mut Repo) {
    repo.edit(SYNC, |text| text.replace(&["WaitOutcome::Signaled { .. } => enter(ctx, cs, ", "true),"].concat(), "WaitOutcome::Signaled { .. } => Ok(Reply::Return(0)),"));
}

/// 自己試験: 待ったまま終わったスレッドを数え続ける。
fn no_abandon(repo: &mut Repo) {
    repo.edit(CALLS, |text| text.replace(&["super::kernel32::sync::abandon(&mut self.kernel32, ", "cs)?;"].concat(), "let _ = cs;"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "sections-rewait",
    kind: crate::Kind::Pin,
    about: "クリティカルセクションを待つスレッドは、抜けたスレッドに起こされて入り直し、待ったまま終わったスレッドは数えない",
    check: sections_rewait,
    breaks: &BREAKS,
};
