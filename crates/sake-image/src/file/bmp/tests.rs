//! BMP の読み方の試験。

use crate::file::tests::matched;

#[test]
fn bitmaps_match_the_measured_rules() {
    assert_eq!(matched(&["bmp-", "bmpfields", "bmppal", "bmpshort"]), 71);
}

#[test]
fn broken_bitmaps_answer_as_windows() {
    assert_eq!(matched(&["broken-bmp", "broken-big-bmp", "garbage"]), 9);
}

#[test]
fn run_lengths_match_the_measured_rules() {
    assert_eq!(matched(&["bmprle"]), 18);
}
