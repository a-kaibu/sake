//! ハードウェアのブレークポイントと監視点の場面 (guest/linux/watchpoint.c) を、本物と sake で比べる。

use sake_testkit::linux;

use super::{agrees_across_turns, place};

/// 場面の名前。
pub(super) const SCENES: [&str; 8] = ["registers", "execute", "watch", "repeat", "stepping", "inherited", "execution", "detached"];

#[test]
fn watchpoints_behave_like_linux() {
    let guest = place(linux::WATCHPOINT).unwrap();
    for scene in SCENES {
        guest.compare(&[scene], &[]).unwrap();
    }
}

/// 順番をどこで替えても、同じ答えになる。
#[test]
fn watchpoints_do_not_depend_on_where_the_turns_change() {
    let guest = place(linux::WATCHPOINT).unwrap();
    for scene in SCENES {
        agrees_across_turns(&guest, &[scene], &[]).unwrap();
    }
}
