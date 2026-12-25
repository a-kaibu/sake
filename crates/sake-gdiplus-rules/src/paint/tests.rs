use proptest::prelude::*;

use super::mix::{Mixer, deep_over, low_word};
use super::sixteen::scatter_row;
use crate::pixel::format::PixelFormat;
use crate::pixel::palette::Palette;
use crate::pixel::spot::pixel;

/// 不透明度を掛けた色。色の値は不透明度を超えない。
fn premultiplied_color() -> impl Strategy<Value = u32> {
    (any::<u8>(), any::<[u8; 3]>()).prop_map(|(alpha, [b, g, r])| u32::from_le_bytes([b.min(alpha), g.min(alpha), r.min(alpha), alpha]))
}

fn painted() -> impl Strategy<Value = PixelFormat> {
    prop::sample::select(vec![PixelFormat::Index8, PixelFormat::Rgb555, PixelFormat::Rgb565, PixelFormat::Rgb24, PixelFormat::Rgb32, PixelFormat::Argb32, PixelFormat::Pargb32, PixelFormat::Argb64])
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
        place in any::<(u32, (u32, u32))>(),
    ) {
        let format = if six { PixelFormat::Rgb565 } else { PixelFormat::Rgb555 };
        let before = row;
        prop_assert_eq!(scatter_row(format, gamma, &mut row, &colors, place), Some(()));
        prop_assert_eq!(row, before);
    }

    #[test]
    fn scattering_an_opaque_color_rounds_each_channel_to_a_neighbor(
        six in any::<bool>(),
        gamma in any::<bool>(),
        mut row in any::<[u8; 16]>(),
        colors in prop::collection::vec(any::<u32>().prop_map(|color| color | 0xff00_0000), 0..=8),
        place in any::<(u32, (u32, u32))>(),
    ) {
        let format = if six { PixelFormat::Rgb565 } else { PixelFormat::Rgb555 };
        let before = row;
        prop_assert_eq!(scatter_row(format, gamma, &mut row, &colors, place), Some(()));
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
}
