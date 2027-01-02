//! `/proc/<番号>/mem` の場面 (guest/linux/procmem.c) を、本物と sake で比べる。

use sake_testkit::linux;

use super::{agrees_across_turns, place};

/// 場面の名前。
pub(super) const SCENES: [&str; 4] = ["own", "child", "replaced", "vector"];

#[test]
fn proc_memory_behaves_like_linux() {
    let guest = place(linux::PROC_MEMORY).unwrap();
    for scene in SCENES {
        guest.compare(&[scene], &[]).unwrap();
    }
}

/// 順番をどこで替えても、同じ答えになる。
#[test]
fn proc_memory_does_not_depend_on_where_the_turns_change() {
    let guest = place(linux::PROC_MEMORY).unwrap();
    for scene in SCENES {
        agrees_across_turns(&guest, &[scene], &[]).unwrap();
    }
}
