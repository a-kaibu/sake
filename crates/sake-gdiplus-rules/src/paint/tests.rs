use proptest::prelude::*;

use super::area::Samples;
use super::cover::{Cover, Line, Strip};
use sake_num::low_word;
use super::mix::{Mixer, deep_over};
use super::shape::Shape;
use super::row::Scattered;
use super::sixteen::{scatter_copy, scatter_row};
use super::trace::trace;
use crate::grid::first_pixel;
use crate::pixel::format::PixelFormat;
use crate::pixel::palette::Palette;
use crate::pixel::spot::pixel;
use sake_geom::Size;
use sake_vector::real::Real;

/// 不透明度を掛けた色。色の値は不透明度を超えない。
fn premultiplied_color() -> impl Strategy<Value = u32> {
    (any::<u8>(), any::<[u8; 3]>()).prop_map(|(alpha, [b, g, r])| u32::from_le_bytes([b.min(alpha), g.min(alpha), r.min(alpha), alpha]))
}

fn painted() -> impl Strategy<Value = PixelFormat> {
    prop::sample::select(vec![PixelFormat::Index8, PixelFormat::Rgb555, PixelFormat::Rgb565, PixelFormat::Rgb24, PixelFormat::Rgb32, PixelFormat::Argb32, PixelFormat::Pargb32, PixelFormat::Argb64])
}

/// 1/16 画素の位置の角。
fn corners() -> impl Strategy<Value = Vec<(i32, i32)>> {
    prop::collection::vec((-64i32..320, -64i32..320), 0..8)
}

/// 画素 `x` の塗る標本の数。
fn at(strip: &Strip, x: u32) -> u32 {
    x.checked_sub(strip.first).and_then(|place| usize::try_from(place).ok()).and_then(|place| strip.counts.get(place)).copied().unwrap_or(0)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn remembering_the_last_pixel_changes_no_answer(
        format in painted(),
        gamma in any::<bool>(),
        colors in prop::collection::vec(any::<u32>(), 1..=16),
        pixels in prop::collection::vec((prop::option::of(prop_oneof![Just(0u32), Just(0x8040_2010), premultiplied_color()]), 0u64..3), 1..24),
    ) {
        let palette = Palette { flags: 0, colors };
        let mut kept = Mixer::new(format, gamma, &palette);
        for (source, value) in pixels {
            prop_assert_eq!(kept.over(source, value), Mixer::new(format, gamma, &palette).over(source, value));
        }
    }

    #[test]
    fn a_nearest_index_is_in_the_palette(gamma in any::<bool>(), colors in prop::collection::vec(any::<u32>(), 1..=256), source in premultiplied_color(), value in any::<u8>()) {
        let palette = Palette { flags: 0, colors };
        let index = Mixer::new(PixelFormat::Index8, gamma, &palette).over(Some(source), u64::from(value));
        prop_assert!(index.is_some_and(|index| usize::try_from(index).is_ok_and(|index| index < palette.colors.len())));
    }

    #[test]
    fn an_opaque_color_replaces_what_is_under(gamma in any::<bool>(), color in any::<u32>(), value in any::<u32>()) {
        let opaque = color | 0xff00_0000;
        let palette = Palette::default();
        for format in [PixelFormat::Argb32, PixelFormat::Pargb32] {
            let laid = Mixer::new(format, gamma, &palette).over(Some(opaque), u64::from(value));
            prop_assert_eq!(laid, Some(u64::from(opaque)));
        }
    }

    #[test]
    fn a_clear_color_keeps_a_premultiplied_pixel(gamma in any::<bool>(), value in premultiplied_color()) {
        let palette = Palette::default();
        prop_assert_eq!(Mixer::new(PixelFormat::Pargb32, false, &palette).over(Some(0), u64::from(value)), Some(u64::from(value)));
        // 光の強さで混ぜても、使わないバイトのある色は透明な色で変わらない。
        prop_assert_eq!(low_word(deep_over(PixelFormat::Rgb32, if gamma { 0 } else { 0x00ff_ffff }, u64::from(value))), value);
    }

    #[test]
    fn clear_colors_leave_a_coarse_row_alone(
        six in any::<bool>(),
        gamma in any::<bool>(),
        mut row in any::<[u8; 16]>(),
        colors in prop::collection::vec(0u32..0x0100_0000, 0..=8),
        (address, column, line) in any::<(u32, u32, u32)>(),
    ) {
        let format = if six { PixelFormat::Rgb565 } else { PixelFormat::Rgb555 };
        let before = row;
        prop_assert_eq!(scatter_row(format, gamma, &mut row, &colors, (address, Scattered { origin: [0, 0], column, line })), Some(()));
        prop_assert_eq!(row, before);
    }

    #[test]
    fn scattering_an_opaque_color_rounds_each_channel_to_a_neighbor(
        six in any::<bool>(),
        gamma in any::<bool>(),
        mut row in any::<[u8; 16]>(),
        colors in prop::collection::vec(any::<u32>().prop_map(|color| color | 0xff00_0000), 0..=8),
        (address, column, line) in any::<(u32, u32, u32)>(),
    ) {
        let format = if six { PixelFormat::Rgb565 } else { PixelFormat::Rgb555 };
        let before = row;
        prop_assert_eq!(scatter_row(format, gamma, &mut row, &colors, (address, Scattered { origin: [0, 0], column, line })), Some(()));
        let widths: [u32; 3] = [5, if six { 6 } else { 5 }, 5];
        for (index, color) in (0u32..).zip(&colors) {
            let mut value = pixel(format, &row, index).unwrap_or(u64::MAX);
            for (width, channel) in widths.into_iter().zip(color.to_le_bytes()) {
                let held = value.checked_rem(1u64.checked_shl(width).unwrap_or(0)).unwrap_or(u64::MAX);
                let low = u64::from(channel).checked_shr(8u32.saturating_sub(width)).unwrap_or(0);
                prop_assert!(held == low || held == low.saturating_add(1));
                value >>= width;
            }
        }
        let drawn = colors.len().saturating_mul(2);
        prop_assert_eq!(row.get(drawn..), before.get(drawn..));
    }

    #[test]
    fn samples_are_counted_like_one_by_one(start in -64i32..64, length in 0i32..96, per in prop::sample::select(vec![1i32, 4, 8]), pixels in 0u32..16) {
        let samples = Samples { start, end: start.saturating_add(length), per };
        let covered = samples.pixels(pixels);
        for pixel in 0..pixels {
            let first = i64::from(pixel).saturating_mul(i64::from(per));
            let slow = (first..first.saturating_add(i64::from(per))).filter(|sample| (i64::from(samples.start)..i64::from(samples.end)).contains(sample)).count();
            prop_assert_eq!(usize::try_from(samples.count(pixel)).ok(), Some(slow));
            prop_assert_eq!(covered.contains(&pixel), slow > 0);
        }
    }

    #[test]
    fn a_shape_paints_no_more_than_full_and_nothing_outside_its_lines(corners in corners(), smoothing in 3u32..6, width in 0u32..16, height in 0u32..16) {
        let shape = Cover::Shape(Shape::of(&corners, smoothing));
        let lines = shape.lines(height);
        for y in 0..height {
            let strip = shape.strip(Line { y, width });
            prop_assert!(strip.columns().end <= width);
            prop_assert!(strip.counts.iter().all(|count| *count <= shape.full()));
            prop_assert!(lines.contains(&y) || strip.counts.iter().all(|count| *count == 0));
        }
    }

    #[test]
    fn moving_a_shape_by_whole_pixels_moves_its_paint(corners in corners(), smoothing in 3u32..6, (right, down) in (0i32..4, 0i32..4)) {
        let moved: Vec<(i32, i32)> = corners.iter().map(|(x, y)| (x.saturating_add(right.saturating_mul(16)), y.saturating_add(down.saturating_mul(16)))).collect();
        let (shape, shifted) = (Shape::of(&corners, smoothing), Shape::of(&moved, smoothing));
        let (right, down) = (right.unsigned_abs(), down.unsigned_abs());
        for y in 0..16 {
            let (strip, other) = (shape.strip(Line { y, width: 32 }), shifted.strip(Line { y: y.saturating_add(down), width: 32 }));
            for x in 0..24 {
                prop_assert_eq!(at(&strip, x), at(&other, x.saturating_add(right)));
            }
        }
    }

    #[test]
    fn trimming_keeps_only_the_asked_columns(first in 0u32..16, counts in prop::collection::vec(0u32..65, 0..16), start in 0u32..32, length in 0u32..16) {
        let strip = Strip { first, counts };
        let range = start..start.saturating_add(length);
        let trimmed = strip.clone().trimmed(&range);
        prop_assert_eq!(trimmed.columns(), strip.columns());
        for x in 0..48 {
            prop_assert_eq!(at(&trimmed, x), if range.contains(&x) { at(&strip, x) } else { 0 });
        }
    }

    #[test]
    fn colors_are_asked_for_the_clipped_columns(first in 0u32..16, counts in prop::collection::vec(0u32..65, 0..16), start in 0u32..32, length in 0u32..16) {
        let strip = Strip { first, counts };
        let across = start..start.saturating_add(length);
        let colors = strip.over(&across, |shown| Ok::<Vec<u32>, ()>(shown.map(|x| x.saturating_add(1)).collect()));
        let inside = |x: &u32| if across.contains(x) { x.saturating_add(1) } else { 0 };
        prop_assert_eq!(colors, Ok(strip.columns().map(|x| inside(&x)).collect::<Vec<u32>>()));
    }

    #[test]
    fn a_line_stays_on_the_picture(from in (-200i32..600, -200i32..600), to in (-200i32..600, -200i32..600), size in (0u32..24, 0u32..24)) {
        if let Some(rows) = trace(from, to, Size { width: size.0, height: size.1 }) {
            prop_assert_eq!(rows.len(), usize::try_from(size.1).unwrap_or(usize::MAX));
            prop_assert!(rows.iter().all(|row| row.end <= size.0));
        }
    }

    #[test]
    fn whole_positions_are_their_own_pixel_and_order_is_kept(whole in -100_000i32..100_000, one in -1000.0f32..1000.0, other in -1000.0f32..1000.0) {
        prop_assert_eq!(first_pixel(Real::from_int(whole)), whole);
        let (low, high) = (Real::from_bits(one.min(other).to_bits()), Real::from_bits(one.max(other).to_bits()));
        prop_assert!(first_pixel(low) <= first_pixel(high));
    }
}

proptest! {
    #[test]
    fn a_copy_scatters_only_what_is_painted(under in any::<[u8; 8]>(), color in any::<u32>(), corner in any::<(u32, u32)>()) {
        let mut row = under;
        let (column, line) = corner;
        let strip = Strip { first: 0, counts: vec![0, 1, 0, 1] };
        prop_assert_eq!(scatter_copy(PixelFormat::Rgb565, &mut row, (&[color; 4], &strip), Scattered { origin: [0, 0], column, line }), Some(()));
        let (cells, _) = row.as_chunks::<2>();
        let (before, _) = under.as_chunks::<2>();
        prop_assert_eq!(cells.first(), before.first());
        prop_assert_eq!(cells.get(2), before.get(2));
    }
}

proptest! {
    #[test]
    fn one_contour_is_the_shape_of_its_corners(corners in proptest::collection::vec((-800i32..800, -800i32..800), 0..6), smoothing in 0u32..6) {
        prop_assert_eq!(crate::paint::shape::Shape::contours(std::slice::from_ref(&corners), smoothing), crate::paint::shape::Shape::of(&corners, smoothing));
    }
}
