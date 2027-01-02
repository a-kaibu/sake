//! `/proc/self/smaps` の場面 (guest/linux/smaps.c) を、本物と sake で比べる。

use sake_testkit::linux;

use super::place;

/// 場面の名前。
pub(super) const SCENES: [&str; 6] = ["anonymous", "advised", "shared", "thirds", "files", "coredump"];

#[test]
fn smaps_match_linux() {
    let guest = place(linux::SIZED_MAPS).unwrap();
    for scene in SCENES {
        guest.compare(&[scene], &[]).unwrap();
    }
}
