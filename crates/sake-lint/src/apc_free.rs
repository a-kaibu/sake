//! 規則 `apc-free`: sake はスレッドへ APC (非同期の手続きの呼び出し) を積まない。
//!
//! kernel32 の WaitForSingleObjectEx と SleepEx は、警告可能な待ちを警告可能でない待ちと同じに扱う (`win/kernel32/wait.rs` の
//! `alerts`)。積まれた APC が無ければ Windows 実機でも同じ答えになる (guest/waittimer.golden の ex_*・guest/sleepex.golden) が、APC を
//! 積む API を足すと、警告可能な待ちは APC を呼んで WAIT_IO_COMPLETION を返さなければならない。ここは APC を
//! 積む API を表に足していないことと、SetWaitableTimer が完了の手続きを拒むことを見る。足すときは、この規則と
//! 一緒に待ちの APC の配達を作る。

use crate::{Repo, Report, Rule};

/// 待機可能タイマ。
const WAITABLE_RS: &str = "crates/sake/src/win/kernel32/waitable.rs";
/// SetWaitableTimer が完了の手続きを拒む行。
const ROUTINE_REFUSAL: &str = "return Err(unsupported(API, Kernel32Case::WaitableTimerRoutine));";
/// スレッドへ APC を積む API。
const APC_QUEUERS: [&str; 6] = [
    "QueueUserAPC",
    "ReadFileEx",
    "WriteFileEx",
    "SetWaitableTimerEx",
    "ReadDirectoryChangesW",
    "NtQueueApcThread",
];

/// APC を積む API が表に無く、SetWaitableTimer が完了の手続きを拒む。
fn apc_free(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/win/", ".rs") {
        for (at, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if !code.starts_with("api!(") {
                continue;
            }
            for name in APC_QUEUERS {
                if code.contains(&format!("\"{name}\"")) {
                    report.add(path, at.saturating_add(1), format!("APC を積む {name} を表に足している (WaitForSingleObjectEx・SleepEx の警告可能な待ちが APC を配らない。win/kernel32/wait.rs の alerts と一緒に作る)"));
                }
            }
        }
    }
    if !repo.text(WAITABLE_RS).contains(ROUTINE_REFUSAL) {
        report.add(WAITABLE_RS, 1, "SetWaitableTimer が完了の手続きを拒んでいない (手続きは APC で呼ぶ。警告可能な待ちが APC を配らない)");
    }
}

/// 規則 apc-free と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "apc-free",
    kind: crate::Kind::Structure,
    about: "スレッドへ APC を積む API (QueueUserAPC・ReadFileEx・SetWaitableTimer の完了の手続きなど) を作らない (警告可能な待ちは APC を配らない)",
    check: apc_free,
    breaks: &[
        |repo| repo.edit("crates/sake/src/win/kernel32/event.rs", |text| text.replacen("    api!(Kernel32, \"SetEvent\", set_event),\n", "    api!(Kernel32, \"SetEvent\", set_event),\n    api!(Kernel32, \"QueueUserAPC\", set_event),\n", 1)),
        |repo| repo.edit(WAITABLE_RS, |text| text.replacen(ROUTINE_REFUSAL, "", 1)),
    ],
};
