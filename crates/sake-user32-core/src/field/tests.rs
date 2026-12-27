use proptest::prelude::*;
use sake_geom::Size;

use super::*;

proptest! {
    #[test]
    fn the_format_stays_inside_the_client(width in -10i32..600, height in -10i32..100, margins in any::<u32>(), cell in -2i32..60) {
        if let Some([left, top, right, bottom]) = format(Size { width, height }, margins, cell) {
            prop_assert!(1 <= left && left < right && right < width);
            prop_assert!(0 <= top && top < bottom && bottom <= height);
            prop_assert_eq!(bottom.saturating_sub(top), cell.min(height));
        }
    }

    #[test]
    fn long_text_is_sent_left(end in 0i32..80_000, right in 1i32..2_000) {
        match scrolled(Ends { text: end, room: right }) {
            Some((sent, caret)) => {
                prop_assert_eq!(i32::from(sent), end.saturating_sub(right).max(0));
                prop_assert!(0 <= caret && caret < right);
            }
            None => prop_assert!(end.saturating_sub(right) > 0xFFFF),
        }
    }

    #[test]
    fn widths_add_up(start in -100i32..100, widths in proptest::collection::vec(0i32..200, 0..50), sent in any::<u16>()) {
        let sum: i32 = widths.iter().sum();
        prop_assert_eq!(advance(start, &widths), Some(start.saturating_add(sum)));
        prop_assert_eq!(advance(i32::MAX, &[1]), None);
        prop_assert_eq!(unsent(start, sent).map(i32::from), Some(start.saturating_sub(i32::from(sent))).filter(|x| *x >= i32::from(i16::MIN)));
    }
}
