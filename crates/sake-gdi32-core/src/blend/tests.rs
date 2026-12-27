use super::{Bgra, Cells, Extents, Formula, Sample, Sizes, channels, packed};
use crate::surface::Depth;
use proptest::prelude::*;
use sake_geom::{Point, Size};
use sake_raster::gdi::region::Area;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_sizes_are_read_by_their_signs(values in proptest::array::uniform4(-2i32..3)) {
        let [a, b, c, d] = values;
        let read = Extents { target: Size { width: a, height: b }, source: Size { width: c, height: d } }.sizes();
        let expected = if values.iter().any(|&value| value < 0) { Sizes::Negative } else if values.contains(&0) { Sizes::Empty } else { Sizes::Full };
        prop_assert_eq!(read, expected);
    }

    #[test]
    fn the_ends_of_the_constant_alpha_pick_one_side(source in any::<[u8; 4]>(), target in any::<[u8; 4]>(), constant in any::<u8>()) {
        let cells = Cells { source, target };
        prop_assert_eq!(Formula::Faded(0).mixed(cells), Some(target));
        prop_assert_eq!(Formula::Faded(255).mixed(cells), Some(source));
        prop_assert_eq!(Formula::Covered(0).mixed(cells), Some(target));
        let mixed = Formula::Faded(constant).mixed(cells).unwrap();
        for ((value, from), to) in mixed.into_iter().zip(source).zip(target) {
            prop_assert!(value >= from.min(to) && value <= from.max(to));
        }
    }

    #[test]
    fn the_key_color_alone_is_left_out(source in any::<[u8; 4]>(), target in any::<[u8; 4]>(), key in any::<[u8; 3]>()) {
        let [blue, green, red, _] = source;
        let copied = (key != [blue, green, red]).then_some([blue, green, red, 0]);
        prop_assert_eq!(Formula::Except(key).mixed(Cells { source, target }), copied);
        prop_assert_eq!(Formula::Except([blue, green, red]).mixed(Cells { source, target }), None);
    }

    #[test]
    fn packing_the_channels_keeps_a_direct_pixel(raw in any::<u32>()) {
        for (depth, mask) in [(Depth::Rgb32, u32::MAX), (Depth::Rgb24, 0x00FF_FFFF), (Depth::Rgb555, 0x7FFF)] {
            let cells = channels(raw & mask, depth).unwrap();
            prop_assert_eq!(packed(Bgra(cells), depth), Some(raw & mask));
        }
        prop_assert_eq!(channels(raw, Depth::Indexed8), None);
    }

    #[test]
    fn a_sample_stays_in_the_source_and_is_the_identity_without_scaling(sw in 1u32..40, sh in 1u32..40, (width, x) in (1u32..40).prop_flat_map(|w| (Just(w), 0..w)), (height, y) in (1u32..40).prop_flat_map(|h| (Just(h), 0..h))) {
        let (x, y) = (i64::from(x), i64::from(y));
        let area = Area::at(Point { x: -3, y: 7 }, Size { width: i64::from(width), height: i64::from(height) });
        let at = Point { x: area.left.saturating_add(x), y: area.top.saturating_add(y) };
        let sample = Sample { area, source: Size { width: sw, height: sh } };
        prop_assert!(sample.index(at).unwrap() < usize::try_from(sw.saturating_mul(sh)).unwrap());
        let same = Sample { area, source: Size { width, height } };
        prop_assert_eq!(same.index(at), usize::try_from(y.saturating_mul(i64::from(width)).saturating_add(x)).ok());
        prop_assert_eq!(same.index(Point { x: area.left.saturating_sub(1), y: at.y }), None);
    }
}
