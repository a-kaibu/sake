//! GIF の読み方の試験。

use crate::file::tests::matched;

#[test]
fn animations_match_the_measured_rules() {
    assert_eq!(matched(&["gif-"]), 12);
}

#[test]
fn broken_animations_answer_as_windows() {
    assert_eq!(matched(&["broken-gif", "broken-big-gif", "cut-gif"]), 99);
}
