//! 子のプロセスとそのスレッドのハンドル (`Object::ChildProcess`・`Object::ChildThread`) を黙って「違う種類」にしない検査。
//!
//! `matches!(…handles.get(…), Some(Object::Thread(_)))` のように片方だけを比べると、CreateProcessA で得たスレッドのハンドルを
//! 「スレッドでない」と答える。全ての種類を並べる `match` か、それをまとめた関数 (`priority::aimed` など) で決める。

use crate::{Repo, Report, Rule};

/// 子のプロセスの側に対の種類のある種類。
const PAIRED: [&str; 2] = ["Some(Object::Thread(", "Some(Object::Process("];

/// 行が、ハンドルの表を引いた答えを対のある種類とだけ `matches!` で比べているか。
fn one_sided(line: &str) -> bool {
    line.contains("matches!(") && line.contains("handles.get(") && PAIRED.iter().any(|kind| line.contains(kind))
}

/// 対のある種類だけを `matches!` で比べない。
pub fn child_handles(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/win/", ".rs") {
        for (at, line) in text.lines().enumerate() {
            if one_sided(line) {
                report.add(path, at.saturating_add(1), "スレッドかプロセスのハンドルを matches! で比べている (子のプロセスのハンドルを違う種類と答える)。全ての種類を並べる match か priority::aimed で決める".to_owned());
            }
        }
    }
}

/// 自己試験: SetThreadPriority がスレッドのハンドルだけを比べる形に戻す。
pub(crate) fn one_sided_match(repo: &mut Repo) {
    repo.append("crates/sake/src/win/kernel32/priority.rs", "\nfn _old(ctx: &Ctx<'_, '_, Kernel32>, handle: u32) -> bool {\n    matches!(ctx.core().handles.get(Handle(handle)), Some(Object::Thread(_)))\n}\n");
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "child-handles",
    kind: crate::Kind::Structure,
    about: "スレッドとプロセスのハンドルは、子のプロセスの側の種類も並べて決める",
    check: child_handles,
    breaks: &[one_sided_match],
};
