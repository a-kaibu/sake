//! 並びの絵と升の性質の試験。

use proptest::prelude::*;
use sake_geom::{Point, Size, Span};

use super::*;

fn raster() -> impl Strategy<Value = Raster> {
    (-4..8_i32, -12..2_i32, 1..8_i32, 1..8_i32).prop_flat_map(|(left, top, width, height)| {
        let pixels = usize::try_from(width.saturating_mul(height)).unwrap_or(0);
        proptest::collection::vec(any::<u8>(), pixels).prop_map(move |levels| Raster { line: [16, 12], area: [left, top, left.saturating_add(width), top.saturating_add(height)], levels, ..Raster::default() })
    })
}

proptest! {
    #[test]
    fn glyphs_add_up_inside_the_bitmap(first in raster(), second in raster(), pen in 0..8_i32) {
        let both = Bitmap::new(Size { width: 24, height: 16 }).map(|mut bitmap| {
            bitmap.draw(&first, 4);
            let before = bitmap.clone();
            bitmap.draw(&second, pen);
            (before, bitmap)
        });
        let alone = Bitmap::new(Size { width: 24, height: 16 }).map(|mut bitmap| {
            bitmap.draw(&second, pen);
            bitmap
        });
        prop_assert!(both.is_some() && alone.is_some());
        if let (Some((before, after)), Some(alone)) = (both, alone) {
            for y in 0..16 {
                for x in 0..24 {
                    prop_assert_eq!(after.level(Point { x, y }), before.level(Point { x, y }).saturating_add(alone.level(Point { x, y })));
                }
            }
        }
    }

    #[test]
    fn a_cell_holds_every_pixel_of_its_columns(glyph in raster(), pen in 0..16_i32, advance in 1..12_i32) {
        let bitmap = Bitmap::new(Size { width: 24, height: 16 }).map(|mut bitmap| {
            bitmap.draw(&glyph, 6);
            bitmap
        });
        prop_assert!(bitmap.is_some());
        if let Some(bitmap) = bitmap {
            let cell = bitmap.cell(Span { start: pen, len: advance });
            for y in 0..16 {
                for x in pen..pen.saturating_add(advance).min(24) {
                    if bitmap.level(Point { x, y }) != 0 {
                        prop_assert!(cell.is_some_and(|[left, top, right, bottom]| left <= x && x.saturating_add(1) < right && top <= y && y.saturating_add(1) < bottom));
                    }
                }
            }
        }
    }
}
