//! 画素の色の計算の性質。

use super::{Back, Cell, Corner, Hidden, Key, cleared, colour_bits, scaled, screen, speckled, under, xored};
use proptest::prelude::{ProptestConfig, prop_assert, prop_assert_eq, proptest};
use sake_raster::color::Rgb;
use sake_raster::geom::Point;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_colour_key_matches_only_its_colour(color: [u8; 3], first: u32, pixel: u32) {
        let [red, green, blue] = color;
        let key = Key::of(u32::from_le_bytes([red, green, blue, 0]));
        let raw = u32::from_le_bytes([blue, green, red, 0]);
        prop_assert_eq!(key, Some(Key::Raw(raw)));
        prop_assert!(Key::Raw(raw).hides(Corner(first), raw));
        let hidden = Key::Raw(raw).hides(Corner(first), pixel);
        prop_assert_eq!(hidden, pixel == raw);
        let as_corner = Key::TopLeft.hides(Corner(first), pixel);
        prop_assert_eq!(as_corner, pixel == first & 0x00FF_FFFF);
        prop_assert!(Key::TopLeft.hides(Corner(first), first & 0x00FF_FFFF));
        prop_assert!(!Key::Never.hides(Corner(first), pixel));
    }

    #[test]
    fn hidden_pixels_are_the_keyed_ones(width in 1..8u32, pixels in proptest::collection::vec(0..3u32, 1..40)) {
        let read: Vec<Option<u32>> = pixels.iter().copied().map(Some).collect();
        let hidden = Hidden::new(width, &read, Key::TopLeft);
        prop_assert!(hidden.is_some());
        let first = pixels.first().copied();
        let columns = usize::try_from(width).unwrap_or(usize::MAX);
        for (y, row) in (0u32..).zip(pixels.chunks(columns)) {
            for (x, &pixel) in (0u32..).zip(row) {
                let marked = hidden.as_ref().is_some_and(|hidden| hidden.at(Cell { x, y }));
                prop_assert_eq!(marked, Some(pixel) == first);
            }
            let outside = hidden.as_ref().is_some_and(|hidden| hidden.at(Cell { x: width, y }));
            prop_assert!(!outside);
        }
    }

    #[test]
    fn scaled_colors_are_the_share_of_the_top_byte(color: [u8; 4]) {
        let out = scaled(color);
        // 各色は、255 倍が「元の色 × 上の 8 ビット」を超えない最も大きい数。上の 8 ビットは変わらない。
        for (&after, before) in out.iter().zip(color).take(3) {
            let limit = u32::from(before).saturating_mul(u32::from(color[3]));
            let held = (0..=255u32).rev().find(|&value| value.saturating_mul(255) <= limit);
            prop_assert_eq!(Some(u32::from(after)), held);
        }
        prop_assert_eq!(out[3], color[3]);
    }

    #[test]
    fn speckles_only_change_half_of_the_pixels(x: u32, y: u32, image: u32, veiled: bool, fore: [u8; 3]) {
        let fore = Rgb { red: fore[0], green: fore[1], blue: fore[2] };
        let drawn = speckled(Point { x, y }, Some(image), veiled, fore);
        if veiled || (x ^ y) & 1 == 1 {
            prop_assert_eq!(drawn, image);
        }
        prop_assert_eq!(drawn >> 24, image >> 24);
    }

    #[test]
    fn colors_under_clear_pixels_drop_the_top_byte(background: u32) {
        let Rgb { red, green, blue } = under(background);
        let low = u32::from_le_bytes([red, green, blue, 0]);
        prop_assert!(low == 0 && background == u32::MAX || low == background & 0x00FF_FFFF);
    }

    #[test]
    fn clearing_the_top_keeps_the_colour(pixel: u32) {
        let [blue, green, red, _] = pixel.to_le_bytes();
        prop_assert_eq!(cleared(pixel).to_le_bytes(), [blue, green, red, 0]);
    }

    #[test]
    fn screening_whitens_every_other_pixel(x: u32, y: u32, old: u32) {
        let even = x % 2 == y % 2;
        let drawn = screen(Cell { x, y }, old);
        prop_assert_eq!(drawn, if even { old } else { 0x00FF_FFFF });
    }

    #[test]
    fn xoring_twice_restores_the_colour(color: [u8; 4], back: [u8; 4]) {
        let once = xored(color, Back(back));
        prop_assert_eq!(xored(once, Back(back)), color);
        prop_assert_eq!(xored(color, Back([0; 4])), color);
        prop_assert_eq!(once == color, back == [0; 4]);
    }

    #[test]
    fn colour_bits_drop_only_the_mask_flag(flags: u32) {
        let masked = colour_bits(flags | 1);
        prop_assert_eq!(colour_bits(flags), masked);
        prop_assert_eq!(colour_bits(flags), (flags % 256) & !1);
    }
}
