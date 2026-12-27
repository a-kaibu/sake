use proptest::prelude::{prop_assert, prop_assert_eq, proptest};

use super::{Cells, DRAWN, Side, folded, source};

proptest! {
    #[test]
    fn a_small_icon_is_doubled(at in 0..DRAWN) {
        prop_assert_eq!(source(at, Side(DRAWN)), at..at.saturating_add(1));
        prop_assert_eq!(source(at, Side(16)).start, at / 2);
    }

    #[test]
    fn every_drawn_pixel_takes_pixels_of_the_icon(at in 0..DRAWN, side in 1u32..600) {
        let taken = source(at, Side(side));
        prop_assert!(taken.start < taken.end && taken.end <= side);
    }

    #[test]
    fn a_folded_bit_is_set_only_when_all_are(width in 1u32..6, height in 1u32..6, column in 0u32..6, line in 0u32..6) {
        let set = folded(Cells { columns: 0..width, lines: 0..height }, |x, y| Some((x, y) != (column, line)));
        prop_assert_eq!(set, Some(!(column < width && line < height)));
        prop_assert_eq!(folded(Cells { columns: 0..width, lines: 0..height }, |_, _| None), None);
    }
}

#[test]
fn a_large_icon_takes_the_pixels_whose_centres_fall_inside() {
    // guest/drawsize.golden の幅 40 と 48。
    for (at, side, taken) in [(0, 40, 0..1), (1, 40, 1..2), (3, 40, 4..5), (31, 40, 39..40), (0, 48, 0..1), (1, 48, 1..3), (0, 64, 0..2)] {
        assert_eq!(source(at, Side(side)), taken, "{at} {side}");
    }
}
