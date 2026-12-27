//! ビットマップの引き方の性質。

use super::Extend;
use sake_geom::Point;
use proptest::prelude::*;

use super::Drawing;
use crate::form::Format;
use crate::image::{Area, Image};
use crate::matrix::IDENTITY;
use crate::paint::{Canvas, Source};
use crate::real::Real;

const SIDE: u32 = 8;

fn blank() -> Option<Image> {
    Image::new([SIDE; 2], Format { code: 87, alpha: 1 })
}

proptest! {
    /// 画素と同じ大きさで等倍に描くと、元の画素がそのまま写る。
    #[test]
    fn a_picture_at_its_own_size_copies_it(seed in any::<u8>(), linear in any::<bool>()) {
        let (mut source, mut target) = blank().zip(blank()).ok_or_else(|| TestCaseError::fail("image"))?;
        for (x, y) in (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y))) {
            let [value, ..] = x.wrapping_mul(31).wrapping_add(y.wrapping_mul(7)).wrapping_add(u32::from(seed)).to_le_bytes();
            source.paint(Point { x, y }, [value, value.wrapping_add(1), value.wrapping_add(2), 255]);
        }
        let drawing = Drawing { image: source.clone(), scale: [Real::ONE; 2], opacity: Real::ONE, linear, opaque: false, extend: [Extend::Clamp; 2] };
        let canvas = Canvas { pixels: [SIDE; 2], area: Area::whole([SIDE; 2].into()), matrix: IDENTITY, world: IDENTITY, scale: IDENTITY, smooth: false };
        let taken = drawing.taken(None, None).ok_or_else(|| TestCaseError::fail("taken"))?;
        let placed = canvas.place(taken.place).map_err(|_| TestCaseError::fail("refused"))?.ok_or_else(|| TestCaseError::fail("empty"))?;
        let picture = drawing.picture(&canvas, &placed, &taken).map_err(|_| TestCaseError::fail("refused"))?;
        placed.fill(&mut target, &Source::Picture(picture.ok_or_else(|| TestCaseError::fail("no picture"))?));
        for (x, y) in (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y))) {
            prop_assert_eq!(target.color(Point { x, y }), source.color(Point { x, y }));
        }
    }

    /// 単位の変換のブラシで塗ると、元の画素がそのまま写る。
    #[test]
    fn a_brush_at_its_own_size_copies_it(seed in any::<u8>(), linear in any::<bool>()) {
        let (mut source, mut target) = blank().zip(blank()).ok_or_else(|| TestCaseError::fail("image"))?;
        for (x, y) in (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y))) {
            let [value, ..] = x.wrapping_mul(31).wrapping_add(y.wrapping_mul(7)).wrapping_add(u32::from(seed)).to_le_bytes();
            source.paint(Point { x, y }, [value, value.wrapping_add(1), value.wrapping_add(2), 255]);
        }
        let drawing = Drawing { image: source.clone(), scale: [Real::ONE; 2], opacity: Real::ONE, linear, opaque: false, extend: [Extend::Clamp; 2] };
        let canvas = Canvas { pixels: [SIDE; 2], area: Area::whole([SIDE; 2].into()), matrix: IDENTITY, world: IDENTITY, scale: IDENTITY, smooth: false };
        let taken = drawing.taken(None, None).ok_or_else(|| TestCaseError::fail("taken"))?;
        let placed = canvas.place(taken.place).map_err(|_| TestCaseError::fail("refused"))?.ok_or_else(|| TestCaseError::fail("empty"))?;
        let picture = drawing.brushed(&canvas, &placed, IDENTITY).map_err(|_| TestCaseError::fail("refused"))?;
        placed.fill(&mut target, &Source::Picture(picture.ok_or_else(|| TestCaseError::fail("no picture"))?));
        for (x, y) in (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y))) {
            prop_assert_eq!(target.color(Point { x, y }), source.color(Point { x, y }));
        }
    }
}
