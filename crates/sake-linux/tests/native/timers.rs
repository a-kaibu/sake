//! タイマー (シグナルで知らせるものと、記述子で読むもの)。

use sake_testkit::linux;

use super::place;

#[test]
fn timers_ring_like_linux() {
    place(linux::CAUGHT).unwrap().compare(&["timers"], &[]).unwrap();
}

#[test]
fn descriptor_timers_match_linux() {
    place(linux::PROCESS).unwrap().compare(&["descriptor_timers"], &[]).unwrap();
}
