//! `/proc` に見えるスレッド。

use sake_testkit::linux;

use super::place;

#[test]
fn thread_directories_match_linux() {
    let mut place = place(linux::CAUGHT).unwrap();
    for scene in ["thread_directories", "thread_directories_ended"] {
        place.compare(&[scene], &[]).unwrap();
    }
}
