//! ptrace: 追う側と追われる側の場面 (guest/linux/ptrace.c) を、本物と sake で比べる。

use sake_testkit::linux;

use super::{agrees_across_turns, place};

/// 場面の名前。`executing` は、特権の利用者の execve が止まるので別。
pub(super) const SCENES: [&str; 30] = ["errors", "stops", "delivery", "calls", "memory", "steps", "faults", "interrupted", "waits", "leaving", "gone", "attaching", "siblings", "threads", "seizing", "followed", "threaded event", "seized fork", "executed", "inquiries", "floating", "exiting", "groups exiting", "exit orphaned", "partial", "peers", "rewritten", "rewritten elsewhere", "masks", "peeked"];

#[test]
fn ptrace_behaves_like_linux() {
    let guest = place(linux::PTRACE).unwrap();
    for scene in SCENES {
        guest.compare(&[scene], &[]).unwrap();
    }
    if std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/proc/self").unwrap()) != 0 {
        guest.compare(&["executing"], &[]).unwrap();
    }
}

/// 追う側と追われる側の順番をどこで替えても、同じ答えになる。
#[test]
fn ptrace_does_not_depend_on_where_the_turns_change() {
    let guest = place(linux::PTRACE).unwrap();
    for scene in SCENES {
        agrees_across_turns(&guest, &[scene], &[]).unwrap();
    }
}
