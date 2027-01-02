use proptest::prelude::*;
use sake_geom::{Rect, Size};
use sake_raster::color::Rgb;

use sake_raster::gdi::region::Area;

use crate::look::{Draw, Ink};

use super::{Band, Drop, ItemQuery, Nested, band_ops, dropped_rect, field_height, item_height, placed_from};

proptest! {
    #[test]
    fn a_field_is_the_cell_and_eight(cell in 0i32..10_000) {
        prop_assert_eq!(field_height(cell), cell.wrapping_add(8));
    }

    #[test]
    fn an_item_is_lower_than_the_field(cell in 1i32..200, which in 0u32..6, count in 0u32..6) {
        let window = Rect { left: 3, top: 5, right: 100, bottom: cell.wrapping_add(13) };
        prop_assert_eq!(item_height(ItemQuery { window, which: u32::MAX, count }), Some(cell.wrapping_add(2)));
        let item = (which == 0 || which < count).then_some(cell);
        prop_assert_eq!(item_height(ItemQuery { window, which, count }), item);
    }

    #[test]
    fn a_child_is_placed_from_the_parent(left in -500i32..500, top in -500i32..500, x in 0i32..20, y in 0i32..20, width in 0i32..200, height in 0i32..50) {
        let outer = Rect { left, top, right: left.wrapping_add(300), bottom: top.wrapping_add(80) };
        let (from, above) = (left.wrapping_add(x), top.wrapping_add(y));
        let inner = Rect { left: from, top: above, right: from.wrapping_add(width), bottom: above.wrapping_add(height) };
        prop_assert_eq!(placed_from(Nested { outer, inner }), [x, y, width, height]);
    }

    #[test]
    fn a_band_spans_the_client(width in 1u32..400, height in 1u32..60, top in 0i64..20, line in 1i64..40, level in any::<u8>()) {
        let color = Rgb { red: level, green: level, blue: level };
        let ops: Vec<Draw<()>> = band_ops(Band { size: Size { width, height }, top, height: line, color });
        let area = Area { left: 0, top, right: i64::from(width), bottom: top.wrapping_add(line) };
        prop_assert_eq!(ops, vec![Draw::Fill(area, Ink::Given(color))]);
    }

    #[test]
    fn the_list_hangs_below_the_field(left in -500i32..500, top in -500i32..500, width in 1i32..400, field in 10i32..60, extra in 0i32..400, initial in 10i32..60) {
        let window = Rect { left, top, right: left.wrapping_add(width), bottom: top.wrapping_add(field) };
        let rect = dropped_rect(Drop { window, requested: initial.wrapping_add(extra), initial });
        prop_assert_eq!(rect, Rect { bottom: window.bottom.wrapping_add(extra), ..window });
    }
}
