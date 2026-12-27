//! 置いた形の塗りの性質。

use sake_geom::Point;
use proptest::prelude::*;

use super::{Canvas, Source, wash};
use crate::figure::{Figure, Outline};
use crate::form::Format;
use crate::image::{Area, Image, Pixel};
use crate::matrix::IDENTITY;
use crate::real::Real;

const SIDE: u32 = 16;

fn canvas(smooth: bool) -> Canvas {
    Canvas { pixels: [SIDE; 2], area: Area::whole([SIDE; 2].into()), matrix: IDENTITY, world: IDENTITY, scale: IDENTITY, smooth }
}

fn blank() -> Option<Image> {
    Image::new([SIDE; 2], Format { code: 87, alpha: 1 })
}

fn inside([left, top, right, bottom]: [u32; 4], x: u32, y: u32) -> bool {
    (left..right).contains(&x) && (top..bottom).contains(&y)
}

/// 左上と大きさから、縁。
fn edges() -> impl Strategy<Value = [u32; 4]> {
    (0..SIDE, 0..SIDE, 1..SIDE, 1..SIDE).prop_map(|(left, top, width, height)| [left, top, left.saturating_add(width).min(SIDE), top.saturating_add(height).min(SIDE)])
}

fn reals(edges: [u32; 4]) -> [Real; 4] {
    edges.map(|at| Real::from_int(at.cast_signed()))
}

proptest! {
    #[test]
    fn a_wash_colours_its_area_only([left, top, right, bottom] in edges(), color in any::<Pixel>()) {
        let mut image = blank().ok_or_else(|| TestCaseError::fail("image"))?;
        let clear = image.color(Point { x: 0, y: 0 });
        wash(&mut image, Area { left, top, right, bottom }, color);
        for (x, y) in (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y))) {
            let expected = if inside([left, top, right, bottom], x, y) { Some(color) } else { clear };
            prop_assert_eq!(image.color(Point { x, y }), expected);
        }
    }

    #[test]
    fn a_solid_fill_of_a_whole_rectangle_colours_it(rect in edges(), [blue, green, red] in any::<[u8; 3]>(), smooth in any::<bool>()) {
        let mut image = blank().ok_or_else(|| TestCaseError::fail("image"))?;
        let clear = image.color(Point { x: 0, y: 0 });
        let canvas = canvas(smooth);
        let placed = canvas.shape(&Figure::of(Outline::rectangle(reals(rect))));
        let placed = placed.map_err(|_| TestCaseError::fail("refused"))?.ok_or_else(|| TestCaseError::fail("empty"))?;
        let color = [blue, green, red, 255];
        placed.fill(&mut image, &Source::Solid(color));
        for (x, y) in (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y))) {
            let expected = if inside(rect, x, y) { Some(color) } else { clear };
            prop_assert_eq!(image.color(Point { x, y }), expected);
        }
    }

    #[test]
    fn tiles_give_at_most_two_triangles_each(tiles in proptest::collection::vec(edges(), 0..4)) {
        let given: Vec<[Real; 4]> = tiles.iter().map(|&rect| reals(rect)).collect();
        prop_assert!(canvas(false).tiled(&given).len() <= given.len().saturating_mul(2));
        prop_assert!(crate::tile::triangles(&given, IDENTITY, [SIDE; 2]).len() <= given.len().saturating_mul(2));
    }
}
