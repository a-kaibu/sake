//! seccomp と no_new_privs の場面 (guest/linux/seccomp.c) を、本物と sake で比べる。

use sake_testkit::linux;

use super::{agrees_across_turns, place};

/// 場面の名前。
pub(super) const SCENES: [&str; 14] = ["queries", "errors", "data", "traps", "pointer", "killing", "strict", "threads", "unprivileged", "executing", "traced", "suspended", "notified", "orphaned"];

#[test]
fn seccomp_behaves_like_linux() {
    let guest = place(linux::SECCOMP).unwrap();
    for scene in SCENES {
        guest.compare(&[scene], &[]).unwrap();
    }
}

/// 順番をどこで替えても、同じ答えになる。
#[test]
fn seccomp_does_not_depend_on_where_the_turns_change() {
    let guest = place(linux::SECCOMP).unwrap();
    for scene in SCENES {
        agrees_across_turns(&guest, &[scene], &[]).unwrap();
    }
}
