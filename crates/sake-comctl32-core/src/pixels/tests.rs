//! 画素の色の計算の性質。

use super::{scaled, speckled, under};
use proptest::prelude::{ProptestConfig, prop_assert, prop_assert_eq, proptest};
use sake_raster::color::Rgb;
use sake_raster::geom::Point;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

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
}
