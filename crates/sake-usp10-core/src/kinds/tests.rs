//! 文字の種類の表と改行の種類の試験。

use super::{RANGES, kind_of};

/// 範囲の両端はその範囲の種類で、範囲の隙間の文字は種類を持たない。
#[test]
fn the_ranges_cover_the_measured_characters() {
    let mut next = 0u32;
    for &(first, last, script, line, _) in &RANGES {
        for unit in next..u32::from(first) {
            assert_eq!(u16::try_from(unit).map(kind_of), Ok(None));
        }
        for unit in [first, last] {
            assert_eq!(kind_of(unit).map(|kind| (kind.script, kind.line)), Some((script, line)));
        }
        next = u32::from(last).strict_add(1);
    }
    assert_eq!(kind_of(u16::MAX), None);
}
