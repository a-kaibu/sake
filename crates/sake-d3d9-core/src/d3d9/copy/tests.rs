//! 写しの位置とバイトの並びの性質の試験。

use super::{Copying, Corner, Strip, extent, lay_rows, placed};
use crate::d3d9::surface::Shape;
use proptest::prelude::{Strategy, any, prop_assert, prop_assert_eq, proptest};
use sake_raster::geom::Rect;

/// 一画素 4 バイトの面積。
fn bytes(width: u32, height: u32) -> u64 {
    u64::from(width).saturating_mul(u64::from(height)).saturating_mul(4)
}

/// A8R8G8B8 の面。
fn shape(width: u32, height: u32) -> Shape {
    Shape { format: 21, usage: 0, pool: 0, width, height, depth: 1 }
}

/// 面の中の矩形。
fn inside() -> impl Strategy<Value = (Shape, Rect<u32>)> {
    (1u32..20, 1u32..20).prop_flat_map(|(width, height)| {
        (0..width, 0..height, 0..width, 0..height).prop_map(move |(a, b, c, d)| {
            let part = Rect { left: a.min(c), top: b.min(d), right: a.max(c).saturating_add(1), bottom: b.max(d).saturating_add(1) };
            (shape(width, height), part)
        })
    })
}

proptest! {
    #[test]
    fn a_rectangle_is_placed_only_inside_the_surface((surface, part) in inside(), left in any::<i32>(), top in any::<i32>()) {
        let [width, height] = extent(part);
        let fits = left >= 0 && top >= 0 && i64::from(left).saturating_add(width.into()) <= surface.width.into() && i64::from(top).saturating_add(height.into()) <= surface.height.into();
        let found = placed(Corner { left, top }, part, surface);
        prop_assert_eq!(found.is_some(), fits);
        if let Some(found) = found {
            prop_assert_eq!(extent(found), [width, height]);
        }
    }

    #[test]
    fn a_strip_covers_the_rows_of_the_rectangle((surface, part) in inside()) {
        let strip = Strip::of(Copying { from: surface, part, to: surface, corner: [part.left, part.top] });
        let [width, height] = extent(part);
        let total = strip.as_ref().map(|strip| strip.bands.iter().map(|_| u64::from(strip.line)).sum::<u64>());
        prop_assert_eq!(total, Some(bytes(width, height)));
        let inside = strip.is_some_and(|strip| strip.bands.iter().all(|band| band.from == band.into && u64::from(band.into).saturating_add(strip.line.into()) <= bytes(surface.width, surface.height)));
        prop_assert!(inside);
    }

    #[test]
    fn rows_are_laid_at_the_pitch(rows in proptest::collection::vec(any::<[u8; 3]>(), 0..5), pitch in 3u32..8) {
        let mut into = vec![0u8; 40];
        lay_rows(&mut into, pitch, rows.iter().map(<[u8; 3]>::as_slice), 3);
        for (at, row) in rows.iter().enumerate() {
            let start = at.saturating_mul(usize::try_from(pitch).unwrap_or(0));
            prop_assert_eq!(into.get(start..start.saturating_add(3)), Some(row.as_slice()));
        }
    }
}
