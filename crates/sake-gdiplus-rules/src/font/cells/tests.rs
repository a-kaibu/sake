use super::WinLine;
use proptest::prelude::*;

proptest! {
    #[test]
    fn the_descent_is_what_the_line_leaves(ascent: u16, descent: u16) {
        let line = u32::from(ascent).saturating_add(u32::from(descent));
        prop_assert_eq!(WinLine { line, ascent }.descent(), Some(descent));
    }

    #[test]
    fn a_line_shorter_than_its_ascent_is_refused(ascent in 1..=u16::MAX) {
        prop_assert_eq!(WinLine { line: u32::from(ascent).saturating_sub(1), ascent }.descent(), None);
    }
}
