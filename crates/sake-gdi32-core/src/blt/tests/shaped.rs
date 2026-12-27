//! 形のある転送と伸縮の転送の性質。

use sake_geom::{Point, Size};

use super::*;
use crate::parallelogram::{Parallelogram, Shape};
use crate::stencil::Stencil;
use crate::stretch::Stretch;

/// `area` の大きさの画素を上の行から並べた番号の値と、その数。
fn packed(area: Area, seed: u32) -> (Vec<u32>, Size<i64>) {
    let size = Size { width: area.right.saturating_sub(area.left), height: area.bottom.saturating_sub(area.top) };
    let count = u32::try_from(size.width.saturating_mul(size.height)).unwrap_or(0);
    ((0..count).map(|index| value(index, seed)).collect(), size)
}

/// `area` の (x, y) に当たる `packed` の値。
fn from_packed(pixels: &[u32], area: Area, x: i64, y: i64) -> u32 {
    let index = y.saturating_sub(area.top).saturating_mul(area.right.saturating_sub(area.left)).saturating_add(x.saturating_sub(area.left));
    usize::try_from(index).ok().and_then(|index| pixels.get(index).copied()).unwrap_or(0)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn an_upright_parallelogram_copies_the_pixels((left, right) in span(), (top, bottom) in span(), seed in any::<u32>(), under in any::<u32>()) {
        let area = Area { left, top, right, bottom };
        let (source, size) = packed(area, seed);
        let corners = [Point { x: left, y: top }, Point { x: right, y: top }, Point { x: left, y: bottom }];
        let Some(Shape::Spread(shape)) = Parallelogram::shape(corners, size) else {
            return Err(TestCaseError::fail("面積のある形"));
        };
        let mut canvas = canvas(0, under);
        let to = target(&canvas, &dc(TARGET)).expect("描ける DC");
        prop_assert_eq!(run(&mut canvas, |canvas, guest| parallelogram(canvas, guest, &to, &shape, &source)), Ok(()));
        prop_assert_eq!(colors(&canvas, TARGET), expected(area, under, |x, y, _| from_packed(&source, area, x, y)));
    }

    #[test]
    fn a_mask_chooses_the_rop_of_each_pixel((left, right) in span(), (top, bottom) in span(), seed in any::<u32>(), under in any::<u32>(), bits in any::<u64>()) {
        let area = Area { left, top, right, bottom };
        let mask: Vec<Rgb> = (0..36u32).map(|bit| rgb(if bits & (1 << bit) != 0 { 0x00FF_FFFF } else { 0 })).collect();
        let stencil = Stencil { size: sake_raster::geom::Size { width: SIDE, height: SIDE }, origin: Point { x: 0, y: 0 }, start: Point { x: 0, y: 0 } };
        // SRCCOPY と SRCINVERT。
        let masked = Masked { mask: Some((stencil, mask)), fore: SRCCOPY, back: 0x66 };
        let mut canvas = canvas(seed, under);
        let from = target(&canvas, &dc(SOURCE)).expect("描ける DC");
        let to = target(&canvas, &dc(TARGET)).expect("描ける DC");
        let source = Source { pixels: &from.pixels, mix: Mix::Same, shift: (0, 0) };
        let drawn = run(&mut canvas, |canvas, guest| masked.draw(canvas, guest, &to, area, source, &Pattern::Solid(0)));
        prop_assert_eq!(drawn, Ok(()));
        let pick = |x: i64, y: i64, old: u32| {
            let white = bits & (1 << y.saturating_mul(6).saturating_add(x)) != 0;
            if white { at(x, y, seed) } else { at(x, y, seed) ^ old }
        };
        prop_assert_eq!(colors(&canvas, TARGET), expected(area, under, pick));
    }

    #[test]
    fn an_unscaled_stretch_is_a_copy((left, right) in span(), (top, bottom) in span(), seed in any::<u32>(), under in any::<u32>(), halftone in any::<bool>()) {
        let area = Area { left, top, right, bottom };
        let (pixels, size) = packed(area, seed);
        // COLORONCOLOR と HALFTONE。
        let mode = if halftone { 4 } else { 3 };
        let stretch = Stretch { source: size, target: size, origin: Point { x: left, y: top }, mode };
        let job = Scaled { pixels: &pixels, stretch, source: Depth::Rgb32, code: SRCCOPY };
        let mut canvas = canvas(0, under);
        let to = target(&canvas, &dc(TARGET)).expect("描ける DC");
        let painted = run(&mut canvas, |canvas, guest| job.draw(canvas, guest, &to, area, &Pattern::Solid(0)));
        prop_assert_eq!(painted, Ok(u64::try_from(pixels.len()).unwrap_or(0)));
        prop_assert_eq!(colors(&canvas, TARGET), expected(area, under, |x, y, _| from_packed(&pixels, area, x, y)));
    }
}
